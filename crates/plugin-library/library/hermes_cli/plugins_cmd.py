# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_cmd.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""``hermes plugins`` CLI subcommand — install, update, remove, and list plugins.

Facade: shared primitives (errors, console/config helpers, manifest reading, discovery, enable/disable
selection) and the dispatch table live here; each verb family lives in a ``plugins_cmd_<topic>.py``
sibling (install, update, remove, git, capabilities, toggle, listing, catalog)."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugins_cmd.py.
def _resolve_git_executable():
    # The ferrmes program folder has no PM-managed tools. The resolver avoids uninstalled macOS Git stubs.
    from hermes_platform.resolver.git import is_usable_git_executable, resolve_usable_git
    from os.path import isfile

    return resolve_usable_git() or next(
        (git for git in ("/usr/bin/git", "/usr/local/bin/git", "/bin/git") if isfile(git) and is_usable_git_executable(git)),
        None,
    )


def _config_value(*keys, default):
    # The gateway reads this config in Rust. The separate command uses the same local and managed files.
    from hermes_cli.config import cfg_get, get_config_path
    from hermes_cli.config_backend import read_config_doc, user_config_ignored
    from hermes_cli.managed_scope import load_managed_config

    try:
        managed = cfg_get(load_managed_config(), *keys, default=None)
        if managed is not None:
            return managed
        return default if user_config_ignored() else cfg_get(read_config_doc(get_config_path()), *keys, default=default)
    except (OSError, ValueError):
        return default
# ----------------------------------------------------------------------------------------------------

import functools
import logging
import shutil
import sys
from pathlib import Path
from typing import NoReturn, Optional
from hermes_constants import get_hermes_home, mkdir_under_hermes_home
from hermes_cli.plugins_manifest import package_manifest_version
from hermes_cli.secret_prompt import masked_secret_prompt
from hermes_cli.plugins_cmd_git import (
    _canonical_source,
    _clone_plugin_repo,
    _git_head_revision,
    _git_resolve_commit,
    _normalize_exact_revision,
    _read_install_metadata,
    _run_plugin_git,
)
from hermes_cli.plugins_cmd_install import _install_plugin_core
from hermes_cli.plugins_cmd_listing import _literal

logger = logging.getLogger(__name__)
_DEFAULT_CLONE_TIMEOUT_SECONDS = 300
_MAX_CLONE_TIMEOUT_SECONDS = 3600
_CLONE_TIMEOUT_HINT = "On a slow connection, raise plugins.clone_timeout_seconds in config.yaml."


class PluginOperationError(Exception):
    """Recoverable plugin install/update failure (CLI exits; HTTP maps to 4xx).

    ``failure_class`` names the raise site for the extension-install metric (a closed name from
    ``shared_metrics_contract.EXTENSION_PLUGIN_FAILURE_CLASSES``); untagged sites read ``other``.
    """

    failure_class = "other"

    def __init__(self, *args, failure_class: Optional[str] = None):
        super().__init__(*args)
        if failure_class is not None:
            self.failure_class = failure_class

    def as_markup(self) -> str:
        # The report already escaped its raw fields. Rich consumes a backslash
        # even before non-tags like [1], so quote every opening bracket only.
        return str(self).replace("[", r"\[[none][/]")


class PluginSourceMoved(PluginOperationError):
    """The source is no longer at the commit the install dialog reviewed. Clients answer it by reading
    the source again (``plugins.manage`` error ``data.reason == "source_moved"``), never by resending."""

    failure_class = "clone_failed"


class PluginScanBlocked(PluginOperationError):
    """Plugin failed the security scan and was not installed."""

    failure_class = "scan_blocked"

    def __init__(self, message: str, scan_result=None):
        super().__init__(message)
        self.scan_result = scan_result


def _console():
    """A fresh Rich console (rich is imported lazily)."""
    from rich.console import Console
    return Console()


def _is_tty() -> bool:
    return sys.stdin.isatty() and sys.stdout.isatty()


def _fail(console, message: str | Text, *, emoji: Optional[bool] = None) -> NoReturn:
    """Print *message* and exit 1."""
    console.print(message, emoji=emoji)
    sys.exit(1)


def _ask_yes(prompt: str, reader=input) -> bool:
    """One y/N question; EOF / Ctrl-C count as "no"."""
    try:
        answer = reader(prompt).strip().lower()
    except (EOFError, KeyboardInterrupt):
        return False
    return answer in {"y", "yes"}


def _clone_timeout_seconds() -> int:
    """Deadline for plugin clone and pinned fetch, scoped to the active profile."""
    value = _config_value("plugins", "clone_timeout_seconds", default=_DEFAULT_CLONE_TIMEOUT_SECONDS)
    if isinstance(value, bool) or not isinstance(value, int) or value < 1:
        logger.warning("plugins.clone_timeout_seconds must be a positive integer; using %ss",
                       _DEFAULT_CLONE_TIMEOUT_SECONDS)
        return _DEFAULT_CLONE_TIMEOUT_SECONDS
    if value > _MAX_CLONE_TIMEOUT_SECONDS:
        logger.warning("plugins.clone_timeout_seconds exceeds %ss; clamping", _MAX_CLONE_TIMEOUT_SECONDS)
        return _MAX_CLONE_TIMEOUT_SECONDS
    return value


def _config_name_set(*keys: str) -> set:
    """A list-valued config key as a set (empty on any failure or non-list)."""
    value = _config_value(*keys, default=[])
    return set(value) if isinstance(value, list) else set()


def _config_str(*keys: str, default: str) -> str:
    """A string config key; empty/missing/failed reads coerce to *default*."""
    return _config_value(*keys, default=default) or default


def _scan_on_install_enabled() -> bool:
    """Install/update-time security scanning; on by default, off via ``plugins.scan_on_install: false``."""
    return bool(_config_value("plugins", "scan_on_install", default=True))


def _scan_plugin_tree(plugin_dir: Path, identifier: str, *, force: bool, scan_decision_cb=None,
                      reviewed_pin: bool = False, reviewed: tuple = (), notes: Optional[list] = None):
    """Scan *plugin_dir* and enforce the install policy.

    Verdicts: safe → proceed; caution → needs confirmation (``force=True`` or a truthy
    ``scan_decision_cb(result)``); dangerous → always blocked (:class:`PluginScanBlocked`).
    *reviewed_pin* marks a tree checked out at a curated-catalog sha: that exact tree passed
    the same scanner at admission with a human reading the caution findings, so caution is
    accepted without a prompt (the Desktop has none). Dangerous still blocks — a signature
    added after review is exactly the case the backstop exists for. *reviewed* is the catalog entry's
    ``reviewed_scan_findings``, which the caller passes only for a tree at that entry's pin: those exact
    findings were read by a maintainer and leave the verdict; each is reported with its reason, appended
    to *notes* (the caller's result ``warnings``, which Desktop and the dashboard show) or else printed.
    Returns the ScanResult, or None when scanning is disabled.
    """
    if not _scan_on_install_enabled():
        return None
    from hermes_cli.plugins_install_scan import (
        format_scan_report, reviewed_finding_lines, scan_plugin, should_allow_plugin_install)
    result = scan_plugin(plugin_dir, source=identifier, reviewed=reviewed)
    reviewed_note = "".join(f"\n  REVIEWED {line}" for line in reviewed_finding_lines(result))
    allowed, reason = should_allow_plugin_install(result, force=force)
    if allowed is None and reviewed_pin:
        allowed, reason = True, "Caution verdict accepted: reviewed catalog pin"

    if allowed is None and scan_decision_cb is not None:
        try:
            if scan_decision_cb(result):
                allowed = True
                reason = "Caution verdict accepted by user"
        except Exception:
            logger.exception("plugin scan decision callback failed")

    if allowed is not True:
        raise PluginScanBlocked(
            f"Security scan blocked plugin install: {reason}\n\n"
            f"{format_scan_report(result)}{reviewed_note}\n"
            "Review the findings above. Install only plugins from sources "
            "you trust. (Scanning can be configured via "
            "plugins.scan_on_install in config.yaml.)",
            scan_result=result)
    logger.info("plugin scan passed for %s: %s", plugin_dir.name, reason)
    if notes is not None:
        notes.extend(f"Security scan: {line}" for line in reviewed_finding_lines(result))
    elif reviewed_note:
        # The reason is catalog text: printed literally, never as Rich markup.
        _console().print(f"Security scan:{reviewed_note}", highlight=False, markup=False, emoji=False)
    return result


def _preserved_files_note(exc: PluginScanBlocked, merged: list[str]) -> str:
    """Scan-block text for a tree that also holds user files preserved from the installed copy."""
    preserved = set(merged)
    findings = exc.scan_result.findings if exc.scan_result is not None else ()
    hits = sorted({f.file for f in findings if f.file in preserved})
    if hits:
        from tools.skills_guard import _one_line

        note = ("These findings come from user files preserved from the installed copy: "
                f"{', '.join(map(_one_line, hits))}. Move or remove them and retry the update.")
    else:
        note = "The scanned tree included user files preserved from the installed copy."
    return f"{exc}\n\n{note}"


def _scan_merged_tree(plugin_dir: Path, identifier: str, merged: Optional[list[str]], **kwargs):
    """:func:`_scan_plugin_tree` for a candidate that may hold carried user files (*merged*).

    A block then names the findings that sit in those files, so user data does not read as a
    malicious upstream revision; the original block stays chained as the cause.
    """
    try:
        return _scan_plugin_tree(plugin_dir, identifier, **kwargs)
    except PluginScanBlocked as exc:
        if not merged:
            raise
        raise PluginScanBlocked(_preserved_files_note(exc, merged), scan_result=exc.scan_result) from exc


def _plugins_dir() -> Path:
    """Return the user plugins directory, creating it if needed."""
    return mkdir_under_hermes_home(get_hermes_home() / "plugins")


def _sanitize_plugin_name(name: str, plugins_dir: Path, *, allow_subdir: bool = False) -> Path:
    """Validate a plugin name and return the safe target path inside *plugins_dir*.

    Raises ``ValueError`` on traversal or a target outside the plugins directory. ``allow_subdir``
    permits forward slashes so category keys like ``web/firecrawl`` can be looked up
    (``..`` and backslashes stay rejected); install paths keep ``False`` — a clone lands top-level.
    """
    if allow_subdir and name:
        name = name.strip("/")
    if not name:
        raise ValueError("Plugin name must not be empty.")
    if name in {".", ".."}:
        raise ValueError(f"Invalid plugin name '{name}': must not reference the plugins directory itself.")
    for bad in ("\\", "..") if allow_subdir else ("/", "\\", ".."):
        if bad in name:
            raise ValueError(f"Invalid plugin name '{name}': must not contain '{bad}'.")

    target = (plugins_dir / name).resolve()
    plugins_resolved = plugins_dir.resolve()
    if target == plugins_resolved:
        raise ValueError(f"Invalid plugin name '{name}': resolves to the plugins directory itself.")
    if plugins_resolved not in target.parents:
        raise ValueError(f"Invalid plugin name '{name}': resolves outside the plugins directory.")
    return target


_GITHUB_BROWSER_SEGMENTS = {
    "actions", "blob", "commit", "commits", "issues", "pull", "pulls", "releases", "tree", "wiki",
}
_URL_SCHEMES = ("https://", "http://", "git@", "ssh://", "file://")


def _resolve_git_url(identifier: str) -> tuple[str, Optional[str]]:
    """Turn an identifier into a cloneable Git URL and optional subdirectory.

    ``http://`` and ``file://`` are accepted but trigger a security warning at install time.
    """
    if identifier.startswith(_URL_SCHEMES):
        if identifier.startswith("https://github.com/"):
            path = identifier[len("https://github.com/") :]
            path = path.split("?", 1)[0].split("#", 1)[0].strip("/")
            parts = path.split("/")
            if len(parts) >= 3 and all(parts[:2]) and parts[2] in _GITHUB_BROWSER_SEGMENTS:
                repo = parts[1].removesuffix(".git")
                subdir = None
                if parts[2] == "tree" and len(parts) >= 5:
                    subdir = "/".join(p for p in parts[4:] if p).strip("/") or None
                return f"https://github.com/{parts[0]}/{repo}.git", subdir

        # Explicit ``#subdir`` fragment — unambiguous for any scheme.
        if "#" in identifier:
            git_url, _, frag = identifier.partition("#")
            return git_url, (frag.strip("/") or None)
        # Natural ``.git/`` boundary (GitHub-style URLs).
        git_url, marker, subdir = identifier.partition(".git/")
        if marker:
            return git_url + ".git", (subdir.strip("/") or None)
        return identifier, None

    # owner/repo[/subdir...] or owner/repo#subdir shorthand (the catalog spells subdirs with ``#``).
    identifier, _, fragment = identifier.partition("#")
    parts = [p for p in identifier.strip("/").split("/") if p]
    if len(parts) >= 2:
        subdir = "/".join([*parts[2:], *fragment.split("/")]).strip("/")
        return f"https://github.com/{parts[0]}/{parts[1]}.git", (subdir or None)
    raise ValueError(
        f"Invalid plugin identifier: '{identifier}'. "
        "Use a Git URL or 'owner/repo' shorthand (optionally with a subdirectory: "
        "'owner/repo/path/to/plugin').")


def _resolve_subdir_within(clone_root: Path, subdir: str) -> Path:
    """Resolve ``subdir`` inside ``clone_root``; ``..``, absolute paths and symlinks may not
    escape the clone. Raises ``PluginOperationError`` if it escapes, is missing, or is a file."""
    clone_root = clone_root.resolve()
    candidate = (clone_root / subdir).resolve()
    if candidate != clone_root and clone_root not in candidate.parents:
        raise PluginOperationError(f"Plugin subdirectory '{subdir}' escapes the repository.",
                                   failure_class="invalid_source")
    if not candidate.exists():
        raise PluginOperationError(f"Plugin subdirectory '{subdir}' does not exist in the repository.",
                                   failure_class="invalid_source")
    if not candidate.is_dir():
        raise PluginOperationError(f"Plugin subdirectory '{subdir}' is not a directory.",
                                   failure_class="invalid_source")
    return candidate


def _repo_name_from_url(url: str) -> str:
    """Repo name from a Git URL (last path component; ssh-style ``git@host:repo`` splits on ':')."""
    name = url.rstrip("/").removesuffix(".git").rsplit("/", 1)[-1]
    if ":" in name:
        name = name.rsplit(":", 1)[-1].rsplit("/", 1)[-1]
    return name


def _native_manifest_file(plugin_dir: Path) -> Optional[Path]:
    """``plugin.yaml`` (or ``plugin.yml``) under *plugin_dir*, or None when neither exists."""
    from pm.plugin_declarations import native_manifest_file

    try:
        return native_manifest_file(plugin_dir)
    except ValueError as exc:
        raise PluginOperationError(str(exc), failure_class="manifest_invalid") from exc


def _has_portable_manifest(plugin_dir: Path) -> bool:
    """True when ``plugin.json`` exists (or is a symlink, even dangling) under *plugin_dir*."""
    portable_file = plugin_dir / "plugin.json"
    return portable_file.exists() or portable_file.is_symlink()


def _load_yaml_manifest(manifest_file: Path):
    """``yaml.safe_load`` of *manifest_file* (``{}`` when empty); raises on any read/parse error."""
    from pm.plugin_declarations import read_native_manifest

    return read_native_manifest(manifest_file)


def _read_manifest(plugin_dir: Path) -> dict:
    """Read a native or portable manifest, preferring native YAML."""
    manifest_file = _native_manifest_file(plugin_dir)
    if manifest_file is None:
        if not _has_portable_manifest(plugin_dir):
            return {}
        try:
            from hermes_cli.agent_plugins import read_agent_plugin_manifest
            return read_agent_plugin_manifest(plugin_dir)[0]
        except Exception as e:
            logger.warning("Failed to read plugin.json in %s: %s", plugin_dir, e)
            return {}
    try:
        return _load_yaml_manifest(manifest_file)
    except Exception as e:
        logger.warning("Failed to read plugin.yaml in %s: %s", plugin_dir, e)
        return {}


def _looks_like_plugin_dir(target: Path) -> bool:
    """True when *target* has a native/portable manifest or a package ``__init__.py``."""
    return (
        _native_manifest_file(target) is not None
        or (target / "plugin.json").exists()
        or (target / "__init__.py").exists())


def _copy_example_files(plugin_dir: Path, console) -> None:
    """Copy ``*.example`` files to their real names (``config.yaml.example`` -> ``config.yaml``),
    never overwriting an existing file so reinstall keeps user config. A symlinked example or
    destination is skipped: copying through it would read or write outside the plugin directory."""
    for example_file in plugin_dir.glob("*.example"):
        real_name = example_file.stem
        real_path = plugin_dir / real_name
        if example_file.is_symlink() or real_path.is_symlink():
            from rich.markup import escape
            console.print(f"[yellow]Warning:[/yellow] Skipped {escape(example_file.name)}: "
                          f"{escape(real_name)} or its example is a symlink", emoji=False)
            continue
        if real_path.exists():
            continue
        try:
            shutil.copy2(example_file, real_path)
            console.print(f"[dim]  Created {real_name} from {example_file.name}[/dim]")
        except OSError as e:
            console.print(f"[yellow]Warning:[/yellow] Failed to copy {example_file.name}: {e}")


def _clone_failure_message(git_url: str, git_error: str) -> str:
    """Plain-words clone failure: what to check (address, network, private repo), raw git text last.

    The text reaches ``_fail`` -> Rich ``console.print``: escape the git output so ``[...]`` in it is
    not parsed as markup."""
    from rich.markup import escape
    return (f"Could not download the plugin from {git_url}. Check the address (browse the catalog "
            "with `hermes plugins search`), check your internet connection, or, if the repository "
            "is private, sign in first with `gh auth login` (or set GITHUB_TOKEN in your .env).\n"
            f"Details: {escape(git_error.strip())}")


# ``plugins.disabled`` is an explicit deny-list that wins over the ``plugins.enabled`` allow-list.
_get_disabled_set = functools.partial(_config_name_set, "plugins", "disabled")
_get_enabled_set = functools.partial(_config_name_set, "plugins", "enabled")


def _plugin_aliases(key: str, entries: Optional[list] = None) -> set:
    """Every spelling a config list may hold for *key*: the key, its bare leaf and the manifest name.
    The loader matches BOTH the canonical key (``web/firecrawl``) and the manifest name
    (``web-firecrawl``), so a stale entry under any form vetoes an enable ("explicit disable wins").
    Pass *entries* to reuse one :func:`_discover_all_plugins` scan across several keys."""
    from hermes_cli.plugin_identity import plugin_identity
    names = {key.split("/")[-1], *plugin_identity(key)}
    names.update(e[0] for e in (_discover_all_plugins() if entries is None else entries) if e[5] == key)
    return names


def _refuse_recalled_entry(entry: Optional[tuple]) -> None:
    """``PluginOperationError`` when the kill list recalls the non-bundled plugin *entry* (a
    :func:`_find_plugin_entry` tuple). Judged on the load-time gate's inputs, its manifest name and its own
    directory: re-resolving the bare leaf could read another plugin's install record (a nested
    ``obs/x`` beside a top-level ``x``)."""
    if entry is not None and entry[3] != "bundled":
        from hermes_cli.plugins_cmd_catalog import refuse_if_installed_removed
        refuse_if_installed_removed(entry[0], entry[4])


class _PluginInventory(list):
    """Six-field plugin rows plus the diagnostics from the same directory scan."""

    def __init__(self, rows=()):
        super().__init__(rows)
        self.errors: dict[Path, str] = {}


def _leaf_matches(entries: _PluginInventory, name: str, *, for_maintenance: bool = False) -> list:
    matches = [row for row in entries if isinstance(row[5], str) and row[5].rsplit("/", 1)[-1] == name]
    if for_maintenance or len(matches) < 2:
        return matches
    return [row for row in matches if row[3] == "entrypoint" or row[4] not in entries.errors] or matches


def _read_manifest_info(d: Path, prefix: str):
    """Read a native or portable manifest and return display metadata."""
    manifest_file = _native_manifest_file(d)
    if manifest_file is None:
        if not _has_portable_manifest(d):
            return None
        try:
            from hermes_cli.agent_plugins import read_agent_plugin_manifest
            manifest = read_agent_plugin_manifest(d)[0]
            name = manifest["name"]
        except Exception:
            return None
    else:
        # Unreadable YAML (or no yaml module) degrades to the directory name, silently.
        try:
            manifest = _load_yaml_manifest(manifest_file)
        except Exception:
            manifest = {}
        if not isinstance(manifest, dict):
            manifest = {}
        name = manifest.get("name", d.name)
    key = f"{prefix}/{d.name}" if prefix else name
    # The declared text (``1.10``, not the float ``1.1``), read as the app's desktop-half marker reads it.
    return name, package_manifest_version(d), manifest.get("description", ""), key


def _manifest_parse_error(dir_path) -> str:
    """Why *dir_path*'s ``plugin.yaml`` does not parse to a mapping, else "". The loader skips such a
    plugin (``parse_manifest_file``), while :func:`_read_manifest_info` still lists it under its directory
    name, so the listing says why it does not load."""
    from hermes_cli.plugins_manifest import parse_manifest_file
    if dir_path is None:
        return ""
    plugin_dir = Path(dir_path)
    try:
        manifest_file = _native_manifest_file(plugin_dir)
        if manifest_file is None or parse_manifest_file(manifest_file, plugin_dir, "user", "") is not None:
            return ""
        _load_yaml_manifest(manifest_file)  # the loader's parse failed: this one names the reason
    except (ValueError, PluginOperationError) as exc:
        return str(exc)
    return f"Could not parse plugin manifest {manifest_file}"


# Manifest kinds active-by-default when bundled (backends auto-load, platforms register lazily,
# model providers go through providers/ discovery). Standalone/exclusive kinds stay opt-in.
_BUNDLED_DEFAULT_ON_KINDS = frozenset({"backend", "platform", "model-provider"})


def _default_on(dir_path, source: str) -> bool:
    """True when a plugin is active without a ``plugins.enabled`` entry (portable ``plugin.json``
    packages have no kind, so never). Bundled default-on kinds always; a user model provider only
    where providers/ discovery loads it (``providers._scan_home_layer``): a
    ``plugins/model-providers/<name>/`` child whose kind is model-provider, or a flat
    ``plugins/<name>/`` child declaring exactly ``kind: model-provider``. Discovery imports any other
    ``model-providers/`` child too, but nothing calls its ``register(ctx)``, so it is not on.

    Entry-point rows store ``module:attr`` in the path slot. That string is not a directory;
    opening it as one is WinError 123 on Windows and aborts the whole plugin list.
    """
    path = Path(dir_path)
    if not path.is_dir():
        return False
    if source != "bundled":
        from providers import _declares_model_provider_kind
        root = _plugins_dir()
        if path.name.startswith(("_", ".")) or path.parent not in (root, root / "model-providers"):
            return False
        if path.parent == root:
            return _declares_model_provider_kind(path)
    manifest_file = _native_manifest_file(path)
    if manifest_file is None:
        return False
    try:
        kind = str(_load_yaml_manifest(manifest_file).get("kind", "standalone")).strip().lower()
    except Exception:
        return False
    return kind == "model-provider" or (source == "bundled" and kind in _BUNDLED_DEFAULT_ON_KINDS)


def _scan_level(base: Path, source: str, skip_names: set, prefix: str, depth: int, seen: dict, broken: dict,
                errors: dict) -> None:
    """Recursive directory scan matching PluginManager._scan_directory_level."""
    if not base.is_dir():
        return
    try:
        children = sorted(base.iterdir())
    except OSError as exc:
        logger.warning("Skipping unreadable plugin directory %s: %s", base, exc)
        return
    for d in children:
        try:
            if not d.is_dir() or (depth == 0 and skip_names and d.name in skip_names):
                continue
            info = _read_manifest_info(d, prefix)
        except (OSError, PluginOperationError) as exc:
            # The PM declaration reader wraps unreadable manifests for install callers;
            # listing still skips them rather than hiding every other plugin.
            logger.warning("Skipping unreadable plugin directory %s: %s", d, exc)
            continue
        if info is None:
            if depth == 0:
                _scan_level(d, source, set(), f"{prefix}/{d.name}" if prefix else d.name, 1, seen, broken, errors)
            continue
        name, version, description, key = info
        src_label = "git" if source == "user" and (d / ".git").exists() else source
        row = (name, version, description, src_label, d, key)
        if error := _manifest_parse_error(d):
            errors[d] = error
            if key not in broken or source != "bundled":
                broken[key] = row
        elif key not in seen or source != "bundled":
            seen[key] = row


def _with_diagnostics(seen: dict, broken: dict, *, for_maintenance: bool) -> list:
    """Keep a broken nested row addressable by key without borrowing a working plugin's name."""
    if broken:
        from hermes_cli.plugin_identity import plugin_identity

        aliases = {alias for name, *_, key in seen.values() for alias in plugin_identity(key, name)}
        # A leaf is a lookup shortcut, not an activation identity. It cannot claim a flat key.
        leaves = {key.rsplit("/", 1)[-1] for key in seen if isinstance(key, str)}
        masked = {
            key for key, row in broken.items()
            if row[3] in ("user", "git") and isinstance(key, str) and "/" in key
        } if for_maintenance else set()
        for key in masked:
            if key in seen and seen[key][3] not in ("user", "git"):
                del seen[key]
        declared = {row[0] for row in seen.values() if isinstance(row[0], str)} if masked else set()
        installed = []
        for key, row in broken.items():
            if key in masked:
                # Keep both installed paths when a flat manifest also declares the nested key.
                installed.append(row if row[0] in declared else (key, *row[1:]))
            elif key not in aliases:
                seen.setdefault(key, (key, *row[1:]) if row[0] in aliases or row[0] in leaves else row)
        return [*seen.values(), *installed]
    return list(seen.values())


def _discover_all_plugins(*, for_maintenance: bool = False) -> _PluginInventory:
    """``(name, version, description, source, dir_path, key)`` for every plugin the loader sees,
    in ``PluginManager.discover_and_load`` order: bundled, user, then entry points — which never
    displace a directory plugin of the same key (see ``PluginManager._discover_and_load_inner``)."""
    seen: dict = {}
    broken: dict = {}
    inventory = _PluginInventory()
    # memory/, context_engine/, computer_use/, model-providers/ and config_backends/ load through dedicated
    # paths, not the PluginManager opt-in surface, so listing them as toggleable plugins would mislead.
    from hermes_cli.plugins import discover_entrypoint_manifests, get_bundled_plugins_dir
    for base, source, skip in (
        (get_bundled_plugins_dir(), "bundled", {"memory", "context_engine", "computer_use", "model-providers", "config_backends"}),
        (_plugins_dir(), "user", set()),
    ):
        _scan_level(base, source, skip, "", 0, seen, broken, inventory.errors)
    # Entry-point plugins are installed as Python packages, so they have no plugin directory.
    for m in discover_entrypoint_manifests():
        seen.setdefault(m.name, (m.name, m.version, m.description, "entrypoint", m.path, m.name))
    inventory.extend(_with_diagnostics(seen, broken, for_maintenance=for_maintenance))
    return inventory


# memory.provider ("" = built-in) and context.engine config accessors.
_get_current_memory_provider = functools.partial(_config_str, "memory", "provider", default="")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
