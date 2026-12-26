# Copied from Hermes Agent v1.0.8, file pm/environments.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Dependency-environment layout: where a project's venv generations live, which one
is selected, and the interpreter inside any venv. Shared by PM and pre-import launchers.

Only stdlib and hermes_constants: environment selection must work before
any dependency from that environment has been imported.
"""

from __future__ import annotations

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


def install_state_dir(project_root: Path) -> Path:
    return named_install_state_dir() or installs_root() / install_key(project_root)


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


if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program pm.environments")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
