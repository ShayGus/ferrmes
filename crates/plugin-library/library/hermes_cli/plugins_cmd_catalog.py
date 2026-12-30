# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_cmd_catalog.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""``hermes plugins`` catalog surface: resolution, provenance sidecar, search/browse/info/validate,
catalog-aware update, plus the dashboard/TUI-facing catalog payload helpers.

Sibling of :mod:`hermes_cli.plugins_cmd` (the installer core, enable/disable state and console helpers
live there and are imported late — this module is imported BY ``plugins_cmd``).
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugins_cmd_catalog.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def raise_if_removed(*candidates):
    """``PluginOperationError`` when any candidate (name or repo URL) is on the kill list."""
    # ferrmes has the list of the release and reads the saved catalog. It does not get a newer catalog yet.
    from ferrmes_plugin_catalog import REMOVED, _live_removed_entries, _match_removed
    from hermes_cli.plugins_cmd import PluginOperationError

    entries = REMOVED + _live_removed_entries()
    for candidate in candidates:
        removed = _match_removed(str(candidate), entries)
        if removed is not None:
            detail = removed.reason or "no reason recorded"
            if removed.date:
                detail += f" (removed {removed.date})"
            raise PluginOperationError(
                f"Plugin '{removed.name}' was removed from the ferrmes plugin catalog and is blocked from "
                f"installation: {detail}", failure_class="removed_from_catalog")


def installed_plugin_removal(name, plugin_dir):
    from ferrmes_plugin_catalog import _installed_plugin_removal

    return _installed_plugin_removal(name, plugin_dir)
# ----------------------------------------------------------------------------------------------------

import datetime
import json
import logging
import os
import shutil
import stat
from pathlib import Path
from typing import Optional
from hermes_cli.plugin_catalog import PluginCatalogEntry, _NAME_RE
from pm.filesystem import is_junction

logger = logging.getLogger(__name__)
CATALOG_SIDECAR = ".hermes-catalog.json"


def looks_like_catalog_name(identifier: str) -> bool:
    """Bare ``[a-z0-9_-]`` token — not a URL, ``owner/repo`` or path."""
    from hermes_cli.plugins_cmd import _URL_SCHEMES
    return bool(identifier) and "/" not in identifier and "\\" not in identifier \
        and not identifier.startswith(_URL_SCHEMES) and bool(_NAME_RE.match(identifier))


def write_catalog_sidecar_record(target: Path, catalog: dict, sha: str) -> None:
    """Human/Desktop-readable ``.hermes-catalog.json`` inside the install dir. It is a CONVENIENCE COPY:
    the authoritative provenance is the ``catalog`` block on the ``.install-metadata.json`` record (see
    :func:`read_catalog_sidecar`), because anything inside the tree is under the repo's control."""
    sidecar = {
        "catalog_name": catalog["name"], "repo": catalog["repo"], "sha": sha,
        "tier": catalog.get("tier") or "community",
        "installed_at": datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds")
        .replace("+00:00", "Z"),
    }
    path = target / CATALOG_SIDECAR
    try:
        # The repo may ship this name (even as a symlink): drop the entry and create a fresh file.
        path.unlink(missing_ok=True)
        with path.open("x", encoding="utf-8") as f:
            f.write(json.dumps(sidecar, indent=2) + "\n")
    except OSError as exc:
        logger.warning("Failed to write catalog sidecar in %s: %s", target, exc)


_PLATFORM_ALIASES = {"windows": "win32", "macos": "darwin"}


def normalized_platforms(platforms: list[str]) -> set[str]:
    """Return catalog platform names in host OS-family vocabulary."""
    return {_PLATFORM_ALIASES.get(value.lower(), value.lower()) for value in platforms}


def _refuse_unsupported_catalog_platform(entry: PluginCatalogEntry) -> None:
    if not entry.platforms:
        return
    from hermes_cli.plugins_cmd import PluginOperationError
    from hermes_platform.host.facts import os_family

    current = os_family()
    if current not in normalized_platforms(entry.platforms):
        raise PluginOperationError(
            f"Plugin '{entry.name}' is unavailable on {current}; supported platforms: "
            f"{', '.join(entry.platforms)}.", failure_class="incompatible",
        )


def catalog_hermes_error(entry: PluginCatalogEntry) -> Optional[str]:
    """``<name> needs Hermes <spec>; this is <version>.`` when the entry's ``requires_hermes`` rejects the
    running Hermes, else ``None``. The verdict IS the plugin.yaml gate's
    (:func:`~hermes_cli.plugins_manifest.requires_hermes_error`): same version source, same comparison, so
    a dev checkout or canary build is judged the same by both, and an unknown version never blocks."""
    from hermes_cli.plugins_manifest import requires_hermes_error, running_hermes_version
    if not requires_hermes_error({"requires_hermes": entry.requires_hermes}):
        return None
    return f"{entry.name} needs Hermes {entry.requires_hermes}; this is {running_hermes_version()}."


def refuse_incompatible_catalog_entry(entry: PluginCatalogEntry) -> None:
    """``PluginOperationError`` when the catalog says *entry* cannot run here: a platform it does not list,
    or a ``requires_hermes`` the running version fails. Every install by catalog name passes through here."""
    from hermes_cli.config import recommended_update_command
    from hermes_cli.plugins_cmd import PluginOperationError
    _refuse_unsupported_catalog_platform(entry)
    reason = catalog_hermes_error(entry)
    if reason:
        raise PluginOperationError(f"{reason} Update Hermes (`{recommended_update_command()}`) and install again.",
                                   failure_class="incompatible")


def install_catalog_entry(entry: PluginCatalogEntry, *, force: bool, ref: Optional[str] = None,
                          allow_removed: bool = False, scan_decision_cb=None, python_deps: bool = True,
                          assume_deps_consent: bool = False, before_swap=None,
                          inspected_sha: Optional[str] = None, scan_notes: Optional[list] = None,
                          capability_consent: Optional[dict] = None) -> tuple:
    """``_install_plugin_core`` at the catalog pin (an explicit *ref* wins) + provenance recorded on the
    install-metadata record at the sha ACTUALLY checked out (a ``--ref`` install is not at the reviewed
    pin, so ``update_available`` must say so). *inspected_sha*: the commit an install dialog showed; the
    checkout must be that commit. *scan_notes* collects the maintainer-reviewed findings the scan let through.
    Returns the core's ``(target, manifest, installed_name)``."""
    from hermes_cli.plugins_cmd import _install_plugin_core
    if not allow_removed:
        raise_if_removed(entry.name, entry.repo)
    refuse_incompatible_catalog_entry(entry)
    target, manifest, installed_name = _install_plugin_core(
        entry.install_identifier, force=force, ref=ref or entry.sha, scan_decision_cb=scan_decision_cb,
        reviewed_pin=entry.sha, reviewed_scan_findings=entry.reviewed_scan_findings, scan_notes=scan_notes,
        python_deps=python_deps, assume_deps_consent=assume_deps_consent,
        allow_removed=allow_removed, before_swap=before_swap, app_title=entry.title or None,
        catalog={"name": entry.name, "repo": entry.repo, "tier": entry.tier, "pin": entry.sha},
        inspected_sha=inspected_sha, capability_consent=capability_consent)
    return target, manifest, installed_name


def refuse_if_installed_removed(name: str, plugin_dir) -> None:
    """``PluginOperationError`` form of :func:`installed_plugin_removal` for ``update``/``enable``, which
    otherwise keep pulling and activating code the catalog recalled."""
    from hermes_cli.plugins_cmd import PluginOperationError
    removed = installed_plugin_removal(name, plugin_dir)
    if removed is not None:
        raise PluginOperationError(
            f"Plugin '{name}' was removed from the Hermes plugin catalog: "
            f"{removed.reason or 'no reason recorded'}. Remove it with `hermes plugins remove {name}`, "
            "or reinstall with `hermes plugins install <source> --force --allow-removed` if you trust it.")


_PRESERVE_SKIP = ("__pycache__", ".git", CATALOG_SIDECAR)
_NO_GIT_REVISION_FILES = frozenset({
    "plugin.yaml", "plugin.yml", "plugin.json", "mcp.json",
    "pyproject.toml", "package.json", "package-lock.json", "uv.lock",
})
_NO_GIT_REVISION_DIRS = frozenset({"dashboard", "desktop", "skills", "sidecar", "node_modules"})
# JS module/JSX variants the guard does not classify as code. Kept local: adding them to
# hermes_cli.plugins_install_scan.CODE_FILE_EXTENSIONS would exempt them from env-secret scan patterns.
_NO_GIT_REVISION_EXTENSIONS = frozenset({".mjs", ".cjs", ".jsx", ".tsx"})


def _skip_preserve(name: str) -> bool:
    """Installer/cache names that are never user state (checked per path component)."""
    return name in _PRESERVE_SKIP or name.endswith(".pyc")


def _revision_owned_without_git(rel: Path) -> bool:
    """True for plugin code/control surfaces an update must never resurrect from the old tree."""
    from hermes_cli.plugins_install_scan import CODE_FILE_EXTENSIONS
    suffix = rel.suffix.lower()
    return (
        suffix in CODE_FILE_EXTENSIONS
        or suffix in _NO_GIT_REVISION_EXTENSIONS
        or rel.as_posix() in _NO_GIT_REVISION_FILES
        or bool(rel.parts and rel.parts[0] in _NO_GIT_REVISION_DIRS)
    )


def _local_changes(target: Path) -> tuple[Optional[list[str]], list[str]]:
    """``(untracked_or_ignored, modified_tracked)`` in a git checkout. The first item is ``None``
    when git cannot classify the installed tree (notably subdirectory installs, which carry no ``.git``)."""
    from hermes_cli.plugins_cmd import PluginOperationError, _resolve_git_executable, _run_plugin_git
    git_exe = _resolve_git_executable()
    if not (target / ".git").exists():
        return None, []
    if not git_exe:
        raise PluginOperationError(
            f"Could not inspect local changes for '{target.name}': git executable is unavailable."
        )
    status = _run_plugin_git(git_exe, target, "status", "--porcelain", "--ignored", "-z", "--untracked-files=all",
                             "--ignored=matching", timeout=30)
    if status.returncode != 0:
        detail = (status.stderr or status.stdout or "git status failed").strip()
        raise PluginOperationError(
            f"Could not inspect local changes for '{target.name}': {detail}"
        )
    local, modified = [], []
    for item in status.stdout.split("\0"):
        if len(item) < 4:
            continue
        code, rel = item[:2], item[3:]
        if any(_skip_preserve(part) for part in Path(rel).parts):
            continue
        (local if code in ("??", "!!") else modified).append(rel)
    return local, modified


def _stash_local_files(target: Path, rels: list[str], stash: Path) -> None:
    for rel in rels:
        src = target / rel
        if src.is_file():
            dst = stash / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)


def _carry_user_files(old: Path, new: Path, local: Optional[list[str]]) -> list[str]:
    """Carry user-owned files into a staged replacement without reviving old plugin code.

    For a git checkout, *local* is the ``??``/``!!`` set and may contain a directory entry
    such as ``data/``; descendants of those entries are copied and win over same-path files in
    the new tree. ``None`` means there is no git checkout, so user-state files absent from the new
    tree are carried while executable/declarative plugin surfaces remain revision-owned. If a
    user-owned path cannot be represented safely in the new tree (a layout clash, or a symlink in a
    git checkout's untracked/ignored set), fail before publication rather than silently dropping it.
    Dirs in ``hermes_cli.plugins_install_scan.EXCLUDED_DIRS`` (``.venv/``, ``node_modules/``, tool caches) are
    install artefacts: they are neither carried nor inspected, so links inside them never stop an update.
    Returns the carried paths (POSIX, relative to the tree) so a later scan block can name them.
    """
    from hermes_cli.plugins_cmd import PluginOperationError
    from hermes_cli.plugins_install_scan import EXCLUDED_DIRS

    keep = {Path(rel) for rel in local or ()}
    linked: list[str] = []
    carried: list[str] = []

    def _user_link(rel: Path) -> None:
        # Git-owned user state that is a symlink is refused, never followed: a link injected after the
        # installer's scan could point outside the plugin root past the guard (which skips links).
        if local is not None and not keep.isdisjoint((rel, *rel.parents)):
            linked.append(rel.as_posix())

    def _walk_error(exc: OSError) -> None:
        raise PluginOperationError(f"Could not preserve user files from '{old}': {exc}") from exc

    def _conflict(rel: Path, reason: str = "its destination conflicts with the updated plugin") -> PluginOperationError:
        return PluginOperationError(
            f"Cannot preserve user file '{rel}': {reason}. The installed plugin was left unchanged."
        )

    for dirpath, dirnames, filenames in os.walk(old, onerror=_walk_error):
        here = Path(dirpath)
        walk = []
        for name in dirnames:
            # The guard's excluded dirs (.venv, node_modules, tool caches) are reproducible install
            # artefacts, not user state: never walk or carry them, so the fresh tree rebuilds them whole
            # (a partial copy has no bin/python or .bin shims and suppresses `npm ci`). Without git,
            # top-level revision-owned dirs are never carried either.
            if (_skip_preserve(name) or name in EXCLUDED_DIRS
                    or (local is None and here == old and name in _NO_GIT_REVISION_DIRS)):
                continue
            if (here / name).is_symlink() or is_junction(here / name):
                _user_link((here / name).relative_to(old))
                continue
            walk.append(name)
        dirnames[:] = walk
        for name in filenames:
            # Skipped directories are pruned above, so only the file name itself needs checking.
            if _skip_preserve(name):
                continue
            src = here / name
            rel = src.relative_to(old)
            if local is None:
                # A no-git subdir install cannot distinguish removed upstream code from user files.
                # Never resurrect known executable/control surfaces.
                if _revision_owned_without_git(rel):
                    continue
            elif keep.isdisjoint((rel, *rel.parents)):
                continue
            try:
                src_mode = src.lstat().st_mode
            except OSError as exc:
                raise PluginOperationError(f"Could not preserve user file '{rel}': {exc}") from exc
            # Only regular files are durable state. FIFOs, sockets and devices are runtime objects.
            # Symlinks are never carried; in a git checkout a user-owned one fails the update below.
            if stat.S_ISLNK(src_mode):
                _user_link(rel)
                continue
            if not stat.S_ISREG(src_mode):
                continue

            dst = new / rel
            if os.path.lexists(dst):
                if is_junction(dst):
                    raise _conflict(rel)
                # A file -> directory clash cannot be skipped: that would delete a user-state file,
                # so keep the live install intact and make the user resolve it.
                if dst.is_dir() and not dst.is_symlink():
                    raise _conflict(rel, "the updated plugin now has a directory at that path")
                if local is None:
                    # A same-shape path belongs to the new revision when git cannot prove otherwise.
                    continue

            parent = new
            source_parent = old
            for part in rel.parent.parts:
                parent /= part
                source_parent /= part
                if os.path.lexists(parent):
                    if is_junction(parent) or parent.is_symlink() or not parent.is_dir():
                        raise _conflict(rel)
                    continue
                try:
                    source_info = source_parent.lstat()
                    if is_junction(source_parent) or not stat.S_ISDIR(source_info.st_mode):
                        raise _conflict(rel, "its source path changed during the update")
                    mode = stat.S_IMODE(source_info.st_mode)
                    parent.mkdir(mode=mode)
                    parent.chmod(mode)
                except PluginOperationError:
                    raise
                except OSError as exc:
                    raise _conflict(rel, "its destination could not be prepared") from exc
            if dst.is_symlink() or dst.is_file():
                dst.unlink()
            shutil.copy2(src, dst, follow_symlinks=False)
            carried.append(rel.as_posix())
    if linked:
        raise PluginOperationError(
            f"Cannot preserve symlinked user file(s) {', '.join(sorted(linked))}: links are not followed "
            "into an update. Replace each with a regular file (or remove it) and retry. "
            "The installed plugin was left unchanged."
        )
    return carried

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
