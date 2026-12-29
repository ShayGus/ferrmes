# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_cmd_install.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""``hermes plugins install``: dependency/env consent, the atomic clone-scan-publish installer core, and
the dashboard/TUI non-interactive install.

Sibling of :mod:`hermes_cli.plugins_cmd` (the facade re-exports the names other modules use and is
imported late here, never at module level).
"""

from __future__ import annotations

import logging
import os
import sys
import tempfile
from contextlib import ExitStack
from contextvars import ContextVar
from pathlib import Path
from typing import Any, Callable, Optional

logger = logging.getLogger(__name__)
# Answers to the dependency questions, reused while one plugin is installed into several profile
# homes that share one environment (memory-provider migration on ``hermes update``, #125794).
_shared_answers: ContextVar[Optional[dict]] = ContextVar("plugin_dependency_answers", default=None)
# Pinned checkouts already cloned in this block, reused while one catalog entry is installed into
# several profile homes (the default plugins on ``hermes update``): ``(url, commit, subdir)`` ->
# ``(copy, head)``, with the copies under a temporary directory removed when the block ends.
_shared_clones: ContextVar[Optional[tuple[Path, dict]]] = ContextVar("plugin_shared_clones", default=None)


def _clone_pinned(tmp_clone: Path, git_url: str, revision: Optional[str], subdir: Optional[str]) -> str:
    """``_clone_plugin_repo``, served from :func:`shared_clones` for a commit already cloned in its block.
    Only an exact commit is shared: a branch may move between two installs."""
    import shutil

    shared = _shared_clones.get()
    if shared is None or revision is None:
        return _pc()._clone_plugin_repo(tmp_clone, git_url, revision, subdir)
    root, clones = shared
    key = (git_url, revision, subdir)
    if key in clones:
        copy, head = clones[key]
        try:
            shutil.copytree(copy, tmp_clone, symlinks=True)
            return head
        except OSError:  # a local copy that fails costs a clone, never the install
            logger.debug("shared plugin clone of %s unusable; cloning again", git_url, exc_info=True)
            shutil.rmtree(tmp_clone, ignore_errors=True)
            del clones[key]
    head = _pc()._clone_plugin_repo(tmp_clone, git_url, revision, subdir)
    copy = None
    try:
        copy = Path(tempfile.mkdtemp(dir=root)) / "plugin"
        shutil.copytree(tmp_clone, copy, symlinks=True)
        clones[key] = (copy, head)
    except OSError:
        logger.debug("could not keep the clone of %s for the next home", git_url, exc_info=True)
        if copy is not None:
            shutil.rmtree(copy, ignore_errors=True)
    return head


def _ask_yes_no(key: tuple, prompt: str, console) -> bool:
    answers = _shared_answers.get()
    if answers is not None and key in answers:
        console.print(f"  [dim]Reusing your answer for the first profile: {'yes' if answers[key] else 'no'}[/dim]")
        return answers[key]
    try:
        accepted = input(prompt).strip().lower() in {"y", "yes"}
    except (EOFError, KeyboardInterrupt):
        accepted = False
    if answers is not None:
        answers[key] = accepted
    return accepted


def _pc():
    """The facade, read at call time: tests patch ``plugins_cmd.<name>`` and sibling calls must see it."""
    from hermes_cli import plugins_cmd
    return plugins_cmd


class _ConsentRefusal(str):
    """A refusal reason (user-facing text) carrying its closed extension-install ``failure_class``,
    so publication classifies the refusal without matching the copy."""

    failure_class: str

    def __new__(cls, text: str, failure_class: str) -> _ConsentRefusal:
        refusal = super().__new__(cls, text)
        refusal.failure_class = failure_class
        return refusal

    def __getnewargs_ex__(self):  # copy/pickle rebuild via __new__, which needs the class
        return (str(self), self.failure_class), {}


def _install_plugin_python_deps(
    manifest: dict, target: Path, console, *, assume_yes: bool = False
) -> tuple[bool, Optional[str]]:
    """Consent gate for plugin python deps (settled 2026-09-02; C13 rework).

    Node sidecar: y/n prompt → ``npm ci`` into the plugin's OWN
    node_modules (separate question, failure never blocks enable).
    Python deps: NO resolution here — the resolve runs inside the ONE
    admission transaction when the enable commits
    (:func:`_admit_and_save_plugin_sets`), so the environment and the
    config always change together or not at all. Returns (consented,
    reason): consented=True when the user accepted (or no prompt was
    needed); a decline/skip returns False and NOTHING is installed.
    Never raises — the caller keeps the plugin installed-but-disabled.
    *assume_yes* is ``--yes-deps``: the user's own non-interactive answer
    to the Python question, so a headless install is not refused (#122134).
    """
    from pm.plugin_declarations import assess_workspace_membership, read_python_declaration

    try:
        declaration = read_python_declaration(target)
        assessment = assess_workspace_membership(declaration)
        deps = assessment.unsatisfied_requirements
        has_python = assessment.needs_member
    except Exception as exc:
        return False, _ConsentRefusal(f"invalid Python dependency declaration: {exc}", "manifest_invalid")
    has_package_json = (target / "package.json").is_file()
    if not has_python and not has_package_json:
        return True, None  # no declared deps at all

    # Node sidecar (package.json): the npm ci executor — separate consent
    # question, same try-then-enable posture. Failure never blocks the
    # python path below.
    node_reason = None
    if has_package_json:
        console.print(f"\n[bold]{manifest.get('name', 'this plugin')}[/bold] declares Node dependencies (package.json).")
        node_ok = sys.stdin.isatty() and sys.stdout.isatty() and _ask_yes_no(
            ("node", manifest.get("name")), "  Install them into the plugin's own node_modules now? [y/N]: ", console)
        if node_ok:
            from pm.workspace import install_node_sidecar

            node_reason = install_node_sidecar(target, explicit=True)
            if node_reason:
                console.print(f"[yellow]⚠[/yellow] Node deps: {node_reason}")
        else:
            console.print("[dim]Skipped Node deps — run `hermes plugins install` again to retry.[/dim]\n")

    if not has_python:
        return True, None
    return _consent_python_deps(manifest.get("name", "this plugin"), deps, console, assume_yes=assume_yes)


def _consent_python_deps(
    plugin_name: str, deps: tuple[str, ...], console, *, assume_yes: bool = False
) -> tuple[bool, Optional[str]]:
    """The y/N gate for Python deps entering the shared environment — install,
    reinstall AND an update that declares new ones all pass through here.
    Returns (consented, reason); never raises. *assume_yes* (``--yes-deps``)
    answers the question on the user's behalf ONLY because the user passed the
    flag; the non-interactive default below stays a refusal."""
    console.print(
        f"\n[bold]{plugin_name}[/bold] declares Python dependencies:"
    )
    if deps:
        for dep in deps:
            console.print(f"  - {dep}")
    else:
        console.print("  - (declared in its pyproject.toml)")

    # An explicit --yes-deps is the user's own answer, TTY or not.
    if assume_yes:
        console.print(
            "[dim]Consent given up front — preparing them without prompting.[/dim]\n"
        )
        return True, None

    # A decline or non-interactive invocation leaves the new plugin disabled.
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        console.print(
            "[dim]Non-interactive install — skipping dependency install. "
            "Run `hermes plugins enable` when ready to prepare them.[/dim]\n"
        )
        return False, _ConsentRefusal("dependency install skipped (non-interactive)", "non_interactive")
    if not _ask_yes_no(("python", plugin_name, deps), "  Prepare these with Hermes through PM now? [y/N]: ", console):
        console.print(
            "[dim]Skipped — run `hermes plugins enable` when ready "
            "to prepare them.[/dim]\n"
        )
        return False, _ConsentRefusal("dependency install declined", "deps_declined")

    # Consent only — the python-deps resolution itself runs inside the ONE
    # admission transaction at enable-commit time (C13): env + config move
    # together or not at all.
    return True, None


def _display_after_install(plugin_dir: Path, identifier: str, *, brief: bool = False) -> None:
    """Show after-install.md if it exists, otherwise a default message (skipped when *brief*)."""
    from rich.markdown import Markdown
    from rich.panel import Panel
    console = _pc()._console()
    after_install = plugin_dir / "after-install.md"
    if brief and not after_install.exists():
        return
    if after_install.exists():
        body, title = Markdown(after_install.read_text(encoding="utf-8-sig")), None
    else:
        body = f"[green bold]Plugin installed:[/] {identifier}\n[dim]Location:[/] {plugin_dir}"
        title = "✓ Installed"
    console.print()
    console.print(Panel(body, border_style="green", title=title, expand=False))
    console.print()


def _check_manifest_version(manifest: dict, plugin_name: str) -> None:
    """Reject manifests declaring a newer ``manifest_version`` than this installer supports."""
    from pm.plugin_declarations import manifest_version_error

    reason = manifest_version_error(manifest, plugin_name)
    if reason:
        from hermes_cli.config import recommended_update_command
        raise _pc().PluginOperationError(f"{reason} Run {recommended_update_command()} to update Hermes.",
                                         failure_class="incompatible")


# The user plugins folder whose children provider discovery imports by placement alone.
_PROVIDER_PLUGINS_FOLDER = "model-providers"


def _refuse_provider_plugins_folder_name(plugin_name: str, target: Path, prior: Optional[dict], source: str) -> None:
    """Refuse installing a plugin AS the provider-plugins folder (any letter case): every package
    inside it would load as a provider while the plugin reads as not enabled. Re-installing an
    existing install of that name from its recorded source (an update's re-clone) is left as it was."""
    if str(plugin_name).casefold() != _PROVIDER_PLUGINS_FOLDER:
        return
    if target.is_dir() and isinstance(prior, dict) and prior.get("source") == source:
        return
    raise _pc().PluginOperationError(
        f"Invalid plugin name '{plugin_name}': {_PROVIDER_PLUGINS_FOLDER} is the folder Hermes reserves for "
        "provider plugins and cannot be used as a plugin's own name. Change the name in the plugin's manifest "
        "to install it.", failure_class="manifest_invalid")


def _read_manifest_for_install(plugin_dir: Path) -> dict:
    """A candidate's unreadable or malformed manifest must stop publication."""
    native = _pc()._native_manifest_file(plugin_dir)
    if native is not None:
        try:
            manifest = _pc()._load_yaml_manifest(native)
        except Exception as exc:
            raise _pc().PluginOperationError(f"Could not read plugin manifest {native}: {exc}",
                                             failure_class="manifest_invalid") from exc
        if not isinstance(manifest, dict):
            raise _pc().PluginOperationError(f"Plugin manifest must be a mapping: {native}",
                                             failure_class="manifest_invalid")
        return manifest
    if not _pc()._has_portable_manifest(plugin_dir):
        return {}
    try:
        from hermes_cli.agent_plugins import read_agent_plugin_manifest
        manifest, diagnostics = read_agent_plugin_manifest(plugin_dir)
    except Exception as exc:
        raise _pc().PluginOperationError(f"Portable plugin manifest validation failed: {exc}",
                                         failure_class="manifest_invalid") from exc
    for diagnostic in diagnostics:
        logger.warning("Agent Plugin install: %s", diagnostic.message)
    return manifest


def _probe_readable(path: Path) -> None:
    """Raise ``OSError`` unless *path* can actually be listed (dir) or opened for reading (file)."""
    if path.is_dir():
        os.listdir(path)
    else:
        with open(path, "rb"):
            pass


def _ensure_tree_readable(root: Path, plugins_dir: Path) -> None:
    """Refuse to ship a tree Hermes cannot read back. A clone can land unreadable (Windows ACL
    inheritance -> WinError 5, a mode-000 file) and discovery would then skip the plugin forever
    (#111804); repair ``u+rX`` where the OS supports it, otherwise fail before anything moves."""
    paths = [root]
    for dirpath, dirnames, filenames in os.walk(root):
        paths.extend(Path(dirpath) / name for name in (*dirnames, *filenames))
    for path in paths:
        try:
            _probe_readable(path)
            continue
        except OSError:
            if os.name != "nt":  # chmod only toggles the read-only bit on Windows; ACLs need icacls
                try:
                    os.chmod(path, os.stat(path).st_mode | (0o500 if path.is_dir() else 0o400))
                except OSError:
                    pass
        try:
            _probe_readable(path)
        except OSError as exc:
            fix = (f'icacls "{plugins_dir}" /grant:r "%USERNAME%":(OI)(CI)F /T' if os.name == "nt"
                   else f"chmod -R u+rX {plugins_dir}")
            raise _pc().PluginOperationError(
                f"Installed file {path.relative_to(root)} is not readable ({exc.strerror or exc}); "
                f"nothing was installed. Fix permissions on {plugins_dir} (e.g. `{fix}`) and retry.",
                failure_class="permission",
            ) from exc


def _refuse_unavailable_portable_plugin(plugin_name: str, tree: Path, app_title: Optional[str] = None) -> None:
    """Refuse a portable plugin whose app is missing here, in the same sentence the runtime surfaces use.

    *app_title* is the catalog's human name for the app ("Blender"); without it the server name stands in."""
    if not (tree / "plugin.json").is_file():
        return
    from hermes_cli.agent_plugins import load_agent_plugin
    from hermes_platform.resolver.availability import availability
    from tools.mcp.errors import availability_problem, describe

    try:
        package = load_agent_plugin(tree, tree.parent / ".hermes-install-data")
    except ValueError as exc:
        raise _pc().PluginOperationError(f"Plugin '{plugin_name}' is unavailable: {exc}.",
                                         failure_class="manifest_invalid") from exc
    for server_decl in package.server_declarations.values():
        result = availability(server_decl.declaration)
        if result.offerable:
            continue
        problem = availability_problem(result)
        reason = (describe(server_decl.declaration, result, problem, display_name=app_title)
                  if problem else f"its app is unavailable ({result.state}).")
        raise _pc().PluginOperationError(f"Can't install plugin '{plugin_name}': {reason}",
                                         failure_class="incompatible")


def interactive_scan_decision(console, verb: str) -> Callable[[Any], bool]:
    """The terminal ``[y/N]`` that accepts a caution verdict, shared by install and update (*verb*)."""
    def decide(scan_result) -> bool:
        from hermes_cli.plugins_install_scan import format_scan_report
        console.print(emoji=False)
        console.print("[yellow]⚠ Security scan flagged this plugin:[/yellow]", emoji=False)
        console.print(format_scan_report(scan_result), markup=False, emoji=False)  # quotes the scanned tree
        return _pc()._is_tty() and _pc()._ask_yes(f"  {verb} anyway? Only continue if you trust the source. [y/N]: ")
    return decide


def _clone_at_reviewed_commit(tmp_clone: Path, git_url: str, requested_revision: Optional[str],
                              inspected_sha: Optional[str], subdir: Optional[str], *, catalog_pin: bool = False) -> str:
    """Clone *git_url* and return the checked-out sha. *inspected_sha* is the commit the install dialog's
    ``inspect`` read and the user reviewed: a branch that moved since is refused, never installed. The
    clone stays an ordinary checkout of the branch (a detached one at the old commit could not ``git
    pull`` later), so the install stays unpinned and ``update`` still follows the branch. A retained pin
    that names another commit is refused too. A *catalog_pin* install clones the catalog's CURRENT pin
    (possibly an annotated tag), which a re-pin since the dialog opened moves: the commit actually checked
    out is what must equal the reviewed one."""
    if not inspected_sha:
        return _clone_pinned(tmp_clone, git_url, requested_revision, subdir)
    sha = _pc()._normalize_exact_revision(inspected_sha)
    if not catalog_pin and requested_revision is not None and requested_revision != sha:
        raise _pc().PluginOperationError(
            f"This plugin is pinned to commit {requested_revision[:12]}, not the commit {sha[:12]} you reviewed. "
            "Reinstall it with that pin, or re-open the install dialog.", failure_class="already_installed")
    head = _clone_pinned(tmp_clone, git_url, requested_revision, subdir)
    git_exe = _pc()._resolve_git_executable()
    if git_exe:
        sha = _pc()._git_resolve_commit(tmp_clone, git_exe, sha)
    if head != sha:
        raise _pc().PluginSourceMoved(
            f"The source changed since you reviewed it: it is now at commit {head[:12]}, not {sha[:12]}. "
            "Re-open the install dialog to review the new version.")
    return head


def _install_plugin_core(
    identifier: str,
    *,
    force: bool,
    accept_caution: Optional[bool] = None,
    ref: Optional[str] = None,
    scan_decision_cb=None,
    reviewed_pin: Optional[str] = None,
    reviewed_scan_findings: tuple = (),
    scan_notes: Optional[list] = None,
    python_deps: bool = True,
    assume_deps_consent: bool = False,
    catalog: Optional[dict] = None,
    allow_removed: bool = False,
    before_swap=None,
    app_title: Optional[str] = None,
    inspected_sha: Optional[str] = None,
    capability_consent: Optional[dict] = None,
) -> tuple[Path, dict, str]:
    """Clone a Git plugin and atomically record its source and exact revision.

    *reviewed_pin* is the curated-catalog sha for this install; the scan trusts the tree
    only when the checked-out revision is exactly that sha (an annotated-tag pin is peeled to
    its commit first — HEAD can only ever be the commit). *reviewed_scan_findings* (the entry's
    maintainer-reviewed findings) reach the scan only under that same condition, so an off-pin
    ``--ref`` checkout is judged on every finding; each one applied is appended to *scan_notes* when given
    (the caller's result ``warnings``) instead of printed. *python_deps* False refuses active
    replacements; it never bypasses PM dependency admission. *assume_deps_consent* is the
    caller's ``--yes-deps`` answer carried into the publication consent gate, so a headless
    install of an active replacement is not refused non-interactively (#122134). *catalog*
    (``{"name", "repo", "tier", "pin"}``) is recorded on the install-metadata record with the
    checked-out sha — provenance lives OUTSIDE the plugin tree, so a repo cannot forge it;
    its ``pin`` is kept only when the checkout satisfies it (a ``--ref`` install is off-pin).
    *allow_removed* records that the user knowingly bypassed the kill list.
    *before_swap(manifest, tree)* runs on the manifest-checked clone BEFORE the security scan, so
    the single scan and portable-package check admit the merged tree (file-count/size limits
    included). It may return the relative paths it merged in, which a scan block then attributes,
    and may raise :class:`PluginOperationError` to abort (re-pin consent). *accept_caution* decides a
    caution scan verdict on its own when *force* only means "replace the existing tree" (an update's
    re-clone); None lets *force* decide both, as ``install --force`` does. *inspected_sha*: see
    :func:`_clone_at_reviewed_commit`."""
    requested_revision = _pc()._normalize_exact_revision(ref) if ref is not None else None
    try:
        git_url, subdir = _pc()._resolve_git_url(identifier)
    except ValueError as e:
        raise _pc().PluginOperationError(str(e), failure_class="invalid_source") from e

    plugins_dir = _pc()._plugins_dir()
    source = _pc()._canonical_source(git_url, subdir)
    old_metadata = _pc()._read_install_metadata()

    # Reinstalling the same pinned source retains its pin, even if its plugin
    # directory was manually removed. Moving a pin requires an explicit --ref.
    if requested_revision is None:
        pins = [e for e in old_metadata.values() if e.get("source") == source and e.get("pinned") is True]
        if len(pins) == 1 and isinstance(pins[0].get("revision"), str):
            requested_revision = _pc()._normalize_exact_revision(pins[0]["revision"])

    with tempfile.TemporaryDirectory(prefix=".install-", dir=plugins_dir) as tmp, ExitStack() as owner:
        tmp_clone = Path(tmp) / "plugin"
        installed_revision = _clone_at_reviewed_commit(tmp_clone, git_url, requested_revision, inspected_sha, subdir,
                                                       catalog_pin=bool(catalog))
        git_exe = _pc()._resolve_git_executable()
        at_reviewed_pin = bool(reviewed_pin) and installed_revision == (
            _pc()._git_resolve_commit(tmp_clone, git_exe, reviewed_pin) if git_exe and reviewed_pin else reviewed_pin)
        tmp_target = _pc()._resolve_subdir_within(tmp_clone, subdir) if subdir else tmp_clone
        _ensure_tree_readable(tmp_target, plugins_dir)
        manifest = _read_manifest_for_install(tmp_target)
        if capability_consent is not None:
            from hermes_cli.plugin_capabilities import validate_install_consent
            validate_install_consent(manifest, installed_revision, capability_consent)
        plugin_name = manifest.get("name") or (
            subdir.rstrip("/").rsplit("/", 1)[-1] if subdir else _pc()._repo_name_from_url(git_url))
        if not allow_removed:  # every install surface lands here, before any dependency is resolved
            from hermes_cli.plugins_cmd_catalog import raise_if_removed
            raise_if_removed(identifier, git_url, str(plugin_name), *((catalog["name"],) if catalog else ()))
        link = plugins_dir / str(plugin_name)
        from pm.filesystem import is_junction
        if "/" not in str(plugin_name) and (link.is_symlink() or is_junction(link)):
            # A provider's own installer (e.g. `mnemosyne-hermes install`) links its package here; the
            # name is fine, the slot is taken. Say so instead of blaming the manifest.
            raise _pc().PluginOperationError(
                f"Plugin '{plugin_name}' is already installed outside the catalog: {link} is a link to "
                f"{os.path.realpath(link)}. Delete that link to install the catalog version.",
                failure_class="already_installed")
        try:
            target = _pc()._sanitize_plugin_name(plugin_name, plugins_dir)
        except ValueError as e:
            raise _pc().PluginOperationError(str(e), failure_class="manifest_invalid") from e
        _refuse_provider_plugins_folder_name(plugin_name, target, old_metadata.get(plugin_name), source)
        _check_manifest_version(manifest, plugin_name)
        # One owner per plugin: an `install --ref` publishing between an unattended updater's hold
        # check and its publication would be overwritten (the updater holds this lock across both).
        from hermes_cli.plugins_auto_update import plugin_update_lock
        owner.enter_context(plugin_update_lock(target))
        old_metadata = _pc()._read_install_metadata()
        prior = old_metadata.get(plugin_name)
        # `install --force --ref` is the documented way to move a pin, so a reinstall of the same
        # source is an update: it replaces the plugin's code, never the user's state.
        tracked_edits: list[str] = []
        if (before_swap is None and force and target.is_dir() and not target.is_symlink()
                and isinstance(prior, dict) and prior.get("source") == source):
            from hermes_cli.plugins_cmd_catalog import _carry_user_files, _local_changes
            local, tracked_edits = _local_changes(target)

            def _carry(_manifest, tree):
                return _carry_user_files(target, tree, local)
            before_swap = _carry
        # A callback may merge user-owned state into the candidate tree; run it first so one scan
        # admits the final bytes.
        merged = before_swap(manifest, tmp_target) if before_swap is not None else None
        # Scan BEFORE anything is moved into place; raises PluginScanBlocked when blocked.
        _pc()._scan_merged_tree(tmp_target, identifier, merged, force=force if accept_caution is None else accept_caution,
                                scan_decision_cb=scan_decision_cb, reviewed_pin=at_reviewed_pin,
                                reviewed=reviewed_scan_findings if at_reviewed_pin else (), notes=scan_notes)
        if not python_deps:
            from pm.plugin_declarations import read_python_declaration
            from pm.plugins_state import is_active_model_provider_dir
            from pm.workspace import enabled_plugin_dirs

            if target.resolve() in enabled_plugin_dirs(installing=target) or (
                is_active_model_provider_dir(tmp_target, target)
                and read_python_declaration(tmp_target).installs_packages
            ):
                raise _pc().PluginOperationError(
                    ("--no-deps cannot replace an active plugin." if target.exists()
                     else "--no-deps cannot install an active model-provider plugin with Python dependencies.")
                    + " Retry without --no-deps; PM must prepare its dependencies before publication.",
                    failure_class="already_installed")
        _refuse_unavailable_portable_plugin(plugin_name, tmp_target, app_title)

        if target.exists() and not force:
            from pm.environments import cli_command_name
            from pm.paths import repo_root

            raise _pc().PluginOperationError(
                f"Plugin '{plugin_name}' already exists. Use force reinstall "
                f"or run `{cli_command_name(repo_root())} plugins update {plugin_name}`.",
                failure_class="already_installed")
        if target.exists() and requested_revision is None and isinstance(prior, dict) and prior.get("pinned") is True:
            raise _pc().PluginOperationError(
                f"Plugin '{plugin_name}' is pinned. Reinstall it with an explicit "
                "--ref <40-character commit SHA> to change its source or revision.", failure_class="already_installed")

        record: dict[str, object] = {
            "pinned": requested_revision is not None,
            "revision": installed_revision,
            "source": source,
        }
        # Saved update_url tag (settled: claims vs provenance): the
        # manifest's update_url is COPIED into the row at install. Check
        # time compares manifest vs tag; a mismatch is needs-fixing and
        # only `hermes plugins trust-update-url` moves the tag.
        if manifest.get("update_url"):
            from hermes_cli.plugins_updates import https_update_url
            try:
                record["update_url"] = https_update_url(manifest["update_url"])
            except ValueError as exc:
                raise _pc().PluginOperationError(f"Plugin '{plugin_name}' {exc}", failure_class="manifest_invalid") from exc
        if catalog:
            # ``sha`` = the commit checked out; ``pin`` = the reviewed catalog sha it satisfies (the
            # annotated-tag object for a tag pin), empty when installed off-pin via ``--ref``.
            record["catalog"] = {
                **catalog,
                "sha": installed_revision,
                "pin": reviewed_pin if at_reviewed_pin else "",
            }
            from hermes_cli.plugins_cmd_catalog import write_catalog_sidecar_record
            write_catalog_sidecar_record(tmp_target, catalog, installed_revision)
        if allow_removed:
            record["allow_removed"] = True
        new_metadata = {**old_metadata, plugin_name: record}
        from hermes_cli.plugins_transaction import publish_plugin

        if tracked_edits:
            from hermes_cli.plugins_cmd_catalog import _stash_local_files
            # Outside the plugins dir: the discovery scanners recurse into every subdirectory there.
            backup = plugins_dir.parent / "plugins-backup" / f"{target.name}-{str(prior.get('revision') or 'old')[:8]}"
            _stash_local_files(target, tracked_edits, backup)
            _pc()._console().print(
                f"[yellow]Local edits to {len(tracked_edits)} tracked file(s) were not carried over; "
                f"copies are under {backup} (re-apply by hand).[/yellow]")
        try:
            publish_plugin(tmp_target, target, old_metadata, new_metadata, require_consent=True,
                           assume_consent=assume_deps_consent)
        except Exception as exc:
            raise _pc().PluginOperationError(f"Plugin '{plugin_name}' was not published: {exc}",
                                             failure_class=_publish_failure_class(exc)) from exc

    if not _pc()._looks_like_plugin_dir(target):
        logger.warning("%s has no plugin.yaml / __init__.py; may not be a valid plugin", plugin_name)
    _pc()._copy_example_files(target, _pc()._console())
    installed_manifest = _pc()._read_manifest(target)
    return target, installed_manifest, installed_manifest.get("name") or target.name


# ---- iuf c1 ----
def _publish_failure_class(exc: BaseException) -> str:
    """Why publication failed, from the exception TYPE at this raise site. Publication is the PM
    dependency sync (plugins_transaction.publish_plugin -> pm.client.sync_venv): a consent refusal
    keeps the class plugins_transaction tagged, a filesystem error keeps its kind, and everything
    else PM raised (InstallError, ResolutionConflict, AdmissionRefused, a worker error) is a
    dependency failure."""
    from hermes_cli.observability.shared_metrics_fields import tagged_failure_class

    tagged = tagged_failure_class(exc) if isinstance(exc, _pc().PluginOperationError) else None
    if tagged and tagged != "other":
        return tagged
    if isinstance(exc, PermissionError):
        return "permission"
    if isinstance(exc, OSError) and not isinstance(exc, (ConnectionError, TimeoutError)):
        return "filesystem_error"
    return "deps_failed"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
