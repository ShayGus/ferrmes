# Copied from Hermes Agent v1.0.8, file pm/environments.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Dependency-environment layout: where a project's venv generations live, which one
is selected, and the interpreter inside any venv. Shared by PM and pre-import launchers.

Only stdlib and hermes_constants: environment selection must work before
any dependency from that environment has been imported.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/environments.py.
def base_venv(project_root):
    from pathlib import Path

    # The program folder supplies Python; a generation only supplies its site-packages.
    return Path(project_root).resolve() / ".venv"


def install_state_dir(project_root):
    from pathlib import Path

    # Hermes names this folder after the path of its checkout, and nothing in the folder says that path. ferrmes also
    # finishes what a Hermes left behind there, so it gives the folder itself in place of the checkout.
    from pm.environments import install_key, installs_root, named_install_state_dir

    if Path(project_root).parent == installs_root():
        return Path(project_root)
    return named_install_state_dir() or installs_root() / install_key(project_root)
# ----------------------------------------------------------------------------------------------------

import hashlib
import json
import os
from pathlib import Path
from hermes_constants import get_default_hermes_root


def install_key(project_root: Path) -> str:
    canonical = str(Path(project_root).resolve())
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()[:16]


def dependency_home_root() -> Path:
    """Scope dependency state like a process launched in the active home."""
    from hermes_constants import get_default_hermes_root, get_hermes_home_override

    override = get_hermes_home_override()
    return get_default_hermes_root(home=override) if override else get_default_hermes_root()


def installs_root() -> Path:
    return dependency_home_root() / "installs"


def named_install_state_dir() -> Path | None:
    """The state folder a launcher named for this process (``HERMES_INSTALL_STATE_DIR``), else ``None``.

    A launcher names one when it starts Hermes on an interpreter it prepared, where the install's own
    state cannot be used: a sandbox that may read the selected environment and nothing else of
    ``installs/<key>`` still sees that folder, cannot read or lock it, and would end at start on it.
    Such a process and its children keep their locks and markers in the named folder. Start-up reads
    nothing from it: the process is not restarted (``prepare_launch``), repairs nothing
    (``recover_if_needed``) and selects no recorded environment (``activate_dependencies``), and a
    command that would build one is refused (``refuse_dependency_change``). A value that is not an
    absolute path names nothing; no ``.env`` or secret source can set it (``LAUNCH_ONLY_ENV_KEYS``).
    """
    # health: allow HX002 -- a launcher's fact about one process tree, read at start before any config loads
    value = os.environ.get("HERMES_INSTALL_STATE_DIR", "").strip()
    return Path(value) if value and Path(value).is_absolute() else None


def refuse_dependency_change() -> None:
    """Refuse to build a dependency environment from a process whose launcher named its state folder.

    The environment would be recorded in that folder, where no process ever selects one, and the
    command would report it installed.
    """
    if named_install_state_dir() is None:
        return
    from pm.package import InstallError

    raise InstallError(
        "venv",
        "this Hermes runs on the Python environment its launcher chose (HERMES_INSTALL_STATE_DIR is set), "
        "and an environment built from here would never be used",
        "run the command from Hermes started outside that launcher",
    )


def runtime_facts_path(project_root: Path) -> Path:
    return install_state_dir(project_root) / "facts.json"


def _payload_manifest(root: Path) -> tuple[dict, Path] | None:
    """The manifest of the sealed payload whose tree is the resolved *root*, with the
    payload directory its entries resolve from, or ``None``.

    The manifest sits at the payload root: beside the tree, or on the tree itself when
    the tree IS the payload root (the Docker image's in-place ``repo: "."`` assembly).
    Every install asks, so a ``manifest.json`` that some other tool left beside a
    checkout, or one with a mistyped field, must read as "not a payload", never as an
    error. Readers then take each field with ``.get`` and treat an absent one as unset.
    """
    for path in (root.parent / "manifest.json", root / "manifest.json"):
        try:
            manifest = json.loads(path.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            continue
        if not isinstance(manifest, dict) or not isinstance(manifest.get("repo"), str):
            continue
        runtime = manifest.get("runtime", {})
        commands = runtime.get("commands", {}) if isinstance(runtime, dict) else None
        well_formed = (isinstance(commands, dict)
                       and isinstance(commands.get("hermes", ""), str)
                       and all(isinstance(manifest.get(key, ""), str) for key in ("venv", "store")))
        if well_formed and (path.parent / manifest["repo"]).resolve() == root:
            return manifest, path.parent
    return None


def _payload_path(payload_root: Path, relative: str, what: str) -> Path:
    """*relative* resolved from the payload root its manifest was read from; a manifest
    may not point outside it."""
    path = (payload_root / relative).resolve()
    if not path.is_relative_to(payload_root):
        raise RuntimeError(f"payload {what} escapes its root")
    return path


def payload_root(project_root: Path) -> Path | None:
    """The sealed payload directory whose manifest owns the resolved *project_root*, or ``None``."""
    payload = _payload_manifest(Path(project_root).resolve())
    return payload[1] if payload else None


def payload_venv(project_root: Path) -> Path | None:
    """The environment a sealed payload ships with its tree, or ``None``."""
    root = Path(project_root).resolve()
    payload = _payload_manifest(root)
    if not payload:
        return None
    venv = payload[0].get("venv")
    return _payload_path(payload[1], venv, "environment") if venv else None


def _payload_hermes_command(root: Path) -> Path | None:
    payload = _payload_manifest(root)
    if not payload:
        return None
    command = payload[0].get("runtime", {}).get("commands", {}).get("hermes")
    return _payload_path(payload[1], command, "launcher") if command else None


def cli_command_name(project_root: Path) -> str:
    """The name a person types to run this install's CLI.

    A desktop channel build publishes its launcher under a qualified name
    (``hermes-canary``) so it never shadows another install's ``hermes``.
    """
    command = _payload_hermes_command(Path(project_root).resolve())
    return command.name.removesuffix(".exe") if command else "hermes"


def selected_venv(project_root: Path) -> Path:
    """Use the committed environment, or the original install before first sync.

    A broken committed selection is an error, not permission to load an older
    dependency set silently. Reading this function never creates user state.
    The record itself is the completion marker: it is only written after
    ``flush_before_selecting``, so the ``pyvenv.cfg`` probe below is a sanity
    check against a vanished tree, not the durability guarantee.
    """
    return _recorded_venv(project_root) or base_venv(project_root)


def committed_venv(project_root: Path) -> Path | None:
    """The environment PM committed for this install (or a sealed payload's own), else ``None``.

    Unlike ``selected_venv`` this never answers with the in-tree ``venv``/``.venv``: that tree
    predates PM and is built for whichever interpreter created it, so loading it from PM's store
    Python mixes ABIs (compiled modules vanish). PM never deletes it: ``legacy_selection`` reads its
    site-packages again whenever this install has no dependency facts.
    """
    return _recorded_venv(project_root) or payload_venv(project_root)


def _recorded_venv(project_root: Path) -> Path | None:
    if named_install_state_dir() is not None:
        # A named state folder selects nothing: its process keeps the interpreter its launcher chose,
        # whatever is written into the folder afterwards.
        return None
    return _read_recorded_venv(install_state_dir(project_root))


def _read_recorded_venv(state: Path) -> Path | None:
    path = state / "facts.json"
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        return None
    except (OSError, ValueError) as exc:
        raise RuntimeError(f"cannot read dependency environment: {path}") from exc
    try:
        fact = data.get("packages", {}).get("venv", {})
        value = fact.get("environment")
    except AttributeError as exc:
        raise RuntimeError(f"invalid dependency environment record: {path}") from exc
    if value is None:
        return None
    if not isinstance(value, str):
        raise RuntimeError("invalid dependency environment path")
    environment = Path(value).resolve()
    generations = state / "environments"
    if not environment.is_relative_to(generations.resolve()) or not (environment / "pyvenv.cfg").is_file():
        raise RuntimeError(f"dependency environment is missing or outside this install: {environment}")
    return environment


def venv_bin_dir(venv: Path, *, windows: bool | None = None) -> Path:
    """``Scripts`` on Windows, ``bin`` elsewhere. Returned unconditionally — callers
    differ on whether a missing venv is an error. *windows* lets a POSIX process
    reason about a Windows layout (update hand-off, launcher repair)."""
    if windows is None:
        windows = os.name == "nt"
    return Path(venv) / ("Scripts" if windows else "bin")


def venv_python(venv: Path, *, windows: bool | None = None) -> Path:
    """The interpreter inside *venv* (may not exist)."""
    bin_dir = venv_bin_dir(venv, windows=windows)
    return bin_dir / ("python.exe" if bin_dir.name == "Scripts" else "python")


def project_python(project_root: Path) -> Path:
    """The interpreter of the committed dependency environment for *project_root*."""
    return venv_python(selected_venv(project_root))


def venv_python_version(venv: Path) -> tuple[int, int] | None:
    """The interpreter version a POSIX venv actually holds, or ``None``.

    ``site_packages`` must not date the tree from the CALLER's ``sys.version_info``:
    an update can rebuild the dependency environment with a different Python than
    the launcher that later imports it. Observed on an app-driven upgrade -- PM
    built the environment with CPython 3.14 while the PATH shim ran 3.11, so the
    shim composed ``lib/python3.11/site-packages`` inside a 3.14 venv, found no
    tree, and failed *after* a successful update.
    """
    try:
        for line in (venv / "pyvenv.cfg").read_text(encoding="utf-8-sig").splitlines():
            key, _, value = line.partition("=")
            if key.strip() not in ("version", "version_info"):  # venv / uv, virtualenv
                continue
            major, _, rest = value.strip().partition(".")
            minor, _, _ = rest.partition(".")
            if major.isdigit() and minor.isdigit():
                return int(major), int(minor)
    except OSError:
        pass
    try:
        candidates = sorted((venv / "lib").glob("python3*"))
    except OSError:
        return None
    for candidate in candidates:
        major, _, rest = candidate.name.removeprefix("python").partition(".")
        minor, _, _ = rest.partition(".")
        if major.isdigit() and minor.isdigit():
            return int(major), int(minor)
    return None


def site_packages(venv: Path) -> Path:
    import sys

    if os.name == "nt":
        return venv / "Lib/site-packages"
    version = venv_python_version(venv) or (sys.version_info.major, sys.version_info.minor)
    return venv / f"lib/python{version[0]}.{version[1]}/site-packages"


def site_import_paths(site_dir: Path) -> list[str]:
    """*site_dir* plus the paths its ``.pth`` files add, read as ``site.addsitedir`` reads them.

    A Windows payload packs pure-Python SDKs into ``<pkg>.hpkg`` archives that ``_hermes_hpkg.pth``
    puts on ``sys.path``, so their metadata is found only there. ``import`` lines never run here.
    """
    paths = [str(site_dir)]
    for pth in sorted(site_dir.glob("*.pth")):
        if pth.name.startswith("."):  # site skips dot-named .pth files
            continue
        for line in pth.read_text(encoding="utf-8-sig").splitlines():
            if line.strip() and not line.startswith(("#", "import ", "import\t")):
                paths.append(str(site_dir / line.rstrip()))
    return paths


def running_from_selected_environment(project_root: Path) -> bool:
    """Does this process run on the environment PM selected for the install (base venv or committed
    generation)?

    A lazy sync from any other interpreter — a build_environment test venv, a developer's own venv,
    a Nix store Python — must not commit the install's selection: activation is a boot decision, so
    this process keeps running unchanged while every process booted afterwards swaps onto a
    generation that lacks whatever the foreign interpreter carried.

    activate_dependencies puts the selection's site-packages on sys.path (unless it is built for
    another Python) without changing sys.prefix, so sys.path is the signal (the same one
    ensure_import reads after a sync).
    """
    import sys

    try:
        selected = site_packages(selected_venv(project_root)).resolve()
    except (OSError, RuntimeError, ValueError):
        return False
    return any(Path(entry).resolve() == selected for entry in sys.path if entry)


_warned_publication_failures: set[tuple[Path, str]] = set()


def _warn_publication_recovery_failure(project_root: Path, exc: RuntimeError) -> None:
    """Warn once per process when an unrecoverable publication journal is skipped at boot."""
    key = (project_root.resolve(), str(exc))
    if key in _warned_publication_failures:
        return
    _warned_publication_failures.add(key)
    import logging

    logging.getLogger(__name__).warning(
        "%s; continuing on the last committed dependency environment (run `hermes pm repair` to resolve)",
        exc)


def _publication_may_expose_plugin_code(project_root: Path) -> bool:
    """Whether an unrecovered publication.json may have left uncommitted plugin code on disk.

    A plugin update journals before it moves the old tree to ``backup`` and the staged tree into
    ``target``, so a surviving backup (or a target a fresh install created) is code the committed
    generation was never built for. Config-only journals never swap code. Anything unreadable
    stays fail-closed.
    """
    try:
        row = json.loads((install_state_dir(project_root) / "publication.json").read_bytes())
        if not isinstance(row, dict):
            return True
        if row.get("kind") != "plugin":
            return False
        target, backup = Path(row["target"]), Path(row["backup"])
        return backup.exists() if row["target_existed"] else target.exists()
    except (OSError, ValueError, KeyError, TypeError):
        return True


if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program pm.environments")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
