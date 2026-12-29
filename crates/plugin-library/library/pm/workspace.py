# Copied from Hermes Agent v1.0.8, file pm/workspace.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Resolve core plus plugin requirements in a writable build snapshot.

Shipped source and locks are inputs, never mutation targets. Candidate
failure propagates without changing plugin configuration or the live venv.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/workspace.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def install_node_sidecar(plugin_dir, *, explicit=False):
    import os
    from pathlib import Path
    import subprocess

    from ferrmes_plugin_tools import npm_executables

    if not (plugin_dir / "package.json").is_file():
        return None
    if not explicit:
        from ferrmes_library import missing_name

        raise missing_name("pm.install", "lazy_installs_allowed")
    action = "ci" if (plugin_dir / "package-lock.json").is_file() else "install"
    try:
        node, npm = npm_executables()
        env = {**os.environ, "PATH": os.pathsep.join([str(Path(node).parent), os.environ.get("PATH", "")])}
        proc = subprocess.run([node, npm, action, "--no-audit", "--no-fund"], cwd=plugin_dir,
                              capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900,
                              env=env, check=False)
    except Exception as exc:
        return f"npm {action} failed to run: {exc}"
    if proc.returncode:
        return f"npm {action} exited {proc.returncode}: {(proc.stderr or proc.stdout or '').strip()[-300:]}"
    return None


def _resolve_target_environment(*, python=None, target_env=None):
    from packaging.markers import default_environment
    from pm.workspace import _target_environment

    if target_env is not None:
        return target_env, True
    if python is not None:
        return _target_environment(python), True
    # Ferrmes builds and loads with the Python executing the admission code.
    return default_environment(), True


def _recorded_extras():
    # The program folder has no selectable core extras.
    return []
# ----------------------------------------------------------------------------------------------------

import json
import stat
import sys
from collections.abc import Iterable, Mapping
from pathlib import Path
from typing import Optional
from pm import paths
from pm.package import InstallError
from pm.plugin_declarations import (
    needs_workspace_member,
    read_python_declaration,
    reference_active,
    selected_member_extras,
    self_references,
)


def member_sources(plugin_dirs) -> dict[Path, Path]:
    """Map installed identities to build inputs, including staged plugin updates."""
    rows = plugin_dirs.items() if isinstance(plugin_dirs, Mapping) else ((path, path) for path in plugin_dirs)
    return {Path(identity).resolve(): Path(source).resolve() for identity, source in rows}


# packaging.markers.default_environment(), computed by the target interpreter itself; stdlib
# only, because that interpreter need not have packaging installed.
_MARKER_ENVIRONMENT_PROBE = """
import json, os, platform, sys
v = sys.implementation.version
level = "" if v.releaselevel == "final" else f"{v.releaselevel[0]}{v.serial}"
print(json.dumps({
    "implementation_name": sys.implementation.name,
    "implementation_version": f"{v.major}.{v.minor}.{v.micro}{level}",
    "os_name": os.name,
    "platform_machine": platform.machine(),
    "platform_release": platform.release(),
    "platform_system": platform.system(),
    "platform_version": platform.version(),
    "python_full_version": platform.python_version(),
    "platform_python_implementation": platform.python_implementation(),
    "python_version": ".".join(platform.python_version_tuple()[:2]),
    "sys_platform": sys.platform,
}))
"""
# Interpreter (resolved path, stat identity) -> its marker environment. A worker serving a pass of
# requests (pm.client.one_worker) asks the same interpreter once instead of once per request.
_TARGET_ENVIRONMENTS: dict[tuple, dict[str, str]] = {}


def _target_environment(python: Path) -> dict[str, str]:
    """The PEP 508 marker environment of the interpreter that installs the generation.

    Asked of *python* rather than taken from this process, because PM can run under a
    bootstrap Python (an older Termux interpreter reports ``linux``) while uv evaluates
    markers against *python*. A replaced interpreter (new inode, size or mtime) is asked again.
    """
    import subprocess

    from pm.filesystem import native

    resolved = Path(native(python)).resolve()
    stat = resolved.stat()
    key = (str(resolved), stat.st_ino, stat.st_size, stat.st_mtime_ns)
    if key not in _TARGET_ENVIRONMENTS and resolved == Path(sys.executable).resolve():
        # The same binary answers identically in this process: a venv interpreter is a link to its
        # base, and none of these markers depend on sys.prefix. Spares a ~0.1 s child per launch.
        answer: list[str] = []
        exec(_MARKER_ENVIRONMENT_PROBE, {"print": answer.append})  # health: allow S102 -- our own constant
        _TARGET_ENVIRONMENTS[key] = json.loads(answer[0])
    if key not in _TARGET_ENVIRONMENTS:
        probe = subprocess.run([native(python), "-I", "-c", _MARKER_ENVIRONMENT_PROBE],
                               capture_output=True, text=True, encoding="utf-8", check=True, timeout=60)
        _TARGET_ENVIRONMENTS[key] = json.loads(probe.stdout)
    return dict(_TARGET_ENVIRONMENTS[key])


def select_workspace_members(
    plugin_dirs: Iterable[Path],
    *,
    project_root: Path | None = None,
    python: Path | None = None,
    target_env: Mapping[str, str] | None = None,
) -> list[Path]:
    """Keep ALL package-declaring plugins if ANY needs a workspace solve, else ``[]``.

    When no plugin needs a workspace member, returning ``[]`` skips venv rebuilds and
    ``uv-cache`` seeding completely. When any plugin forces a shared ``uv`` solve, every
    package-declaring plugin stays in the workspace so ``uv`` enforces all of their
    constraints together (preventing an unsatisfied plugin from downgrading a package
    pinned by a core-satisfied plugin).
    """
    declaring = [(path, decl) for path in plugin_dirs
                 if (decl := read_python_declaration(path)).installs_packages]
    if not declaring:
        return []
    resolved_env, target_known = _resolve_target_environment(python=python, target_env=target_env)
    if not any(
        needs_workspace_member(
            decl,
            project_root=project_root,
            target_env=resolved_env,
            allow_marker_skip=target_known,
        )
        for _path, decl in declaring
    ):
        return []
    return [path for path, _decl in declaring]


def enabled_plugin_entries(*, proposed_home=None, enabled=None, disabled=None,
                           installing: Path | None = None,
                           skip_invalid_secondary: bool = False,
                           staged: Path | None = None) -> list[tuple[Path, str, Path]]:
    """``(home plugins dir, selection key, plugin dir)`` for every selected plugin, in config order.

    The key is what the home's config names, so a caller can edit that home's selection.
    """
    from pm.plugins_state import enabled_selection

    selection = enabled_selection(
        proposed_home=proposed_home, enabled=enabled, disabled=disabled, installing=installing,
        skip_invalid_secondary=skip_invalid_secondary, staged=staged,
    )
    entries = []
    for plugins_dir, pairs in selection.items():
        for name, tree in pairs:
            plugin_dir = tree if tree is not None else selected_plugin_dir(plugins_dir, name, installing=installing)
            if plugin_dir is not None:
                entries.append((plugins_dir, name, plugin_dir))
    return entries


def selected_plugin_dir(plugins_dir: Path, name: str, *, installing: Path | None = None) -> Path | None:
    """The tree a home's selection key names: the first installed tree in *plugins_dir* the key names
    (``hermes_cli.plugin_identity``, the loader's rule), else the dir it names by path there
    (``plugin_identity.path_tree``: a manifest-less or staged tree, the home's own ``<name>`` before a core-era
    key's catalog dir), then core's, else None."""
    from hermes_cli.plugin_identity import installed_trees, path_tree
    from pm.plugins_state import _is_directory

    relative = Path(name)
    if relative.is_absolute() or ".." in relative.parts:
        raise InstallError("venv", f"invalid plugin key: {name}")
    trees = installed_trees(plugins_dir)
    named = next((tree for tree, identity in trees.items() if name in identity), None)
    if named is not None:
        return named
    by_path = path_tree(plugins_dir, name, trees, installing=installing)
    if by_path is not None:
        return by_path[0]
    plugin_dir = paths.repo_root() / "plugins" / relative
    return plugin_dir if _is_directory(plugin_dir) else None


def enabled_plugin_dirs(*, proposed_home=None, enabled=None, disabled=None,
                        installing: Path | None = None, skip_invalid_secondary: bool = False,
                        staged: Path | None = None) -> list[Path]:
    """Resolve the effective plugin selection without filtering dependency declarations."""
    entries = enabled_plugin_entries(proposed_home=proposed_home, enabled=enabled, disabled=disabled,
                                     installing=installing, skip_invalid_secondary=skip_invalid_secondary,
                                     staged=staged)
    return list(dict.fromkeys(plugin_dir for _plugins_dir, _name, plugin_dir in entries))


def staged_plugin_active(staged: Path, target: Path) -> bool:
    """Whether *target* is selected once *staged* replaces it: enabled by config, or a default-on
    model-provider judged on the STAGED manifest (an update may add or drop ``kind: model-provider``)."""
    from pm.plugins_state import is_active_model_provider_dir

    return (target.resolve() in enabled_plugin_dirs(installing=target, staged=staged)
            or is_active_model_provider_dir(staged, target))


def core_requirement_error(declaration, extras: Iterable[str] | None = None,
                           target: Mapping[str, str] | None = None) -> Optional[str]:
    """Why the plugin's applicable requirement on ``hermes-agent`` rejects the running Hermes.

    PM satisfies ``hermes-agent`` from the checkout itself: a runtime requirement naming it is
    dropped, and a selected extra naming it binds to the workspace root, where uv ignores the
    specifier. So the specifier is judged here, PEP 440 like any requirement, under *extras*
    (the core extras the build selects; ``None`` reads the recorded selection) and the markers
    of *target* (the installing interpreter; ``None`` is this process, which the loader runs
    in). The identity is the one ``requires_hermes`` reads (the committed pyproject version is
    a placeholder); with none (``unknown``) nothing is judged. It is read only for a plugin
    that names core: the read walks git, and every plugin passes here at startup.
    """
    import tomllib

    from packaging.markers import default_environment
    from packaging.version import InvalidVersion, Version

    from hermes_cli.plugins_manifest import running_hermes_version
    from pm.install import _extra_key

    if declaration.external:
        return None
    environment = default_environment() if target is None else target
    specs, installed = list(declaration.requirements), set()
    if declaration.pyproject is not None:
        document = tomllib.loads(declaration.pyproject.read_text(encoding="utf-8-sig"))
        installed = selected_member_extras(document, _recorded_extras() if extras is None else extras, environment)[0]
        specs += [spec for name, values in document["project"].get("optional-dependencies", {}).items()
                  if _extra_key(name) in installed for spec in values]
    pins = [requirement for requirement in self_references(specs, "hermes-agent")
            if requirement.specifier and reference_active(requirement, ("", *sorted(installed)), environment)]
    if not pins:
        return None
    current = running_hermes_version()
    try:
        Version(current)
    except InvalidVersion:
        return None
    rejected = [str(requirement) for requirement in pins
                if not requirement.specifier.contains(current, prereleases=True)]
    return f"requires {rejected[0]}, running {current}" if rejected else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
