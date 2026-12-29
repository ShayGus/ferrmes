# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_loader.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin loading: directory/entry-point module import, deferred bundled platforms, portable packages,
dependency/config-schema warnings. Mixed into :class:`hermes_cli.plugins.PluginManager`.

Origin-internal names (``PluginContext``, ``LoadedPlugin``, ``_PLUGINS_DEBUG`` …) are imported lazily
through ``hermes_cli.plugins`` so tests that patch them on the origin keep working.
"""

from __future__ import annotations

import importlib
import importlib.metadata
import importlib.util
import re
from pathlib import Path
from typing import Any, Optional


def _dist_name(req: str) -> str:
    return re.split(r"[<>=!~\[;\s]", req, maxsplit=1)[0].strip()


def _dist_installed(req: str, path: Optional[list[str]] = None,
                    walked: Optional[set[tuple[str, str]]] = None) -> Optional[bool]:
    """Best-effort probe: a distribution the requirement accepts is installed (on ``path`` when given,
    else this process's ``sys.path``); ``None`` when unprobeable. The version counts: a running
    process holding ``x 1.2`` cannot serve a plugin that now requires ``x>=1.3``. So do its extras:
    ``httpcore[http2]`` with ``h2`` absent fails the plugin's imports just the same. ``walked`` is
    the (distribution, extra) pairs already followed in this check."""
    walked = set() if walked is None else walked
    dist = _dist_name(req)
    if not dist:
        return None
    try:
        found = next(iter(importlib.metadata.distributions(name=dist, path=path) if path
                          else importlib.metadata.distributions(name=dist)), None)
    except Exception:
        return None
    if found is None:
        return False
    try:
        from packaging.requirements import Requirement
        from packaging.utils import canonicalize_name
        parsed = Requirement(req)
        if not parsed.specifier.contains(found.version, prereleases=True):
            return False
    except (ImportError, ValueError):  # no packaging, or an unparseable requirement/version: presence decides
        return True
    for extra in sorted(parsed.extras):
        # *walked* ends cycles between extras, within one distribution or across several
        # (``alpha[x]`` -> ``beta[y]`` -> ``alpha[x]``), as ``pm.nix_admission._unmet`` does.
        edge = (canonicalize_name(parsed.name), canonicalize_name(extra))
        if edge in walked:
            continue
        walked.add(edge)
        if any(_dist_installed(dep, path, walked) is False for dep in _extra_requirements(found, extra)):
            return False
    return True


def _extra_requirements(found: importlib.metadata.Distribution, extra: str) -> list[str]:
    """What ``found`` requires only for ``extra`` (the marker holds with it, not without it), as
    requirement strings without their marker; its base requirements were the installer's job."""
    from packaging.requirements import InvalidRequirement, Requirement

    wanted = []
    for line in found.requires or ():
        try:
            dep = Requirement(line)
            if dep.marker is not None and dep.marker.evaluate({"extra": extra}) \
                    and not dep.marker.evaluate({"extra": ""}):
                dep.marker = None
                wanted.append(str(dep))
        except (InvalidRequirement, ValueError, KeyError):
            continue
    return wanted


def missing_python_dependencies(manifest: Any) -> list[str]:
    """The plugin's effective Python requirements (:func:`_declared_requirements`) this process
    cannot import.

    A requirement whose environment marker excludes this interpreter is never missing: PM does not
    install it here, so reporting it would ask for a restart or repair that can never help."""
    return unsatisfied_python_requirements(_declared_requirements(manifest))


def unsatisfied_python_requirements(requirements: tuple[str, ...]) -> list[str]:
    return [req for req in requirements if _applies_here(req) and _dist_installed(req) is False]


def _declared_requirements(manifest: Any) -> tuple[str, ...]:
    """What PM installs into Hermes's environment for this plugin: its declaration read the way
    admission reads it (``pm.plugin_declarations.read_python_declaration`` — an authored
    ``pyproject.toml`` first, then ``python_dependencies`` / ``pip_dependencies``; nothing for a
    ``python_runtime: external`` sidecar). A plugin with no directory (an entry point) has only its
    manifest list."""
    path = getattr(manifest, "path", None)
    if not path or not Path(path).is_dir():
        return tuple(getattr(manifest, "python_dependencies", None) or ())
    return _directory_requirements(Path(path))


def _directory_requirements(path: Path) -> tuple[str, ...]:
    from pm.plugin_declarations import read_python_declaration
    try:
        return read_python_declaration(path).install_requirements
    except (OSError, ValueError):  # a declaration PM cannot read is refused at admission, not ours to report
        return ()


def hermes_fit_error(manifest: Any) -> Optional[str]:
    """Why this Hermes is not one the plugin accepts: ``requires_hermes``, then the plugin's own
    requirement on ``hermes-agent``. PM's build leaves such a plugin out by the same gate
    (``pm.workspace.hermes_fit_error``), so it is skipped here rather than imported without its
    dependencies, and loads again once Hermes fits."""
    from hermes_cli.plugins_manifest import requires_hermes_error

    reason = requires_hermes_error(manifest)
    path = getattr(manifest, "path", None)
    if reason or not path or not Path(path).is_dir():
        return reason
    from pm.plugin_declarations import read_python_declaration
    from pm.workspace import core_requirement_error
    try:
        return core_requirement_error(read_python_declaration(Path(path)))
    except (OSError, ValueError):  # a declaration PM cannot read is refused at admission, not ours to report
        return None


def _applies_here(req: str) -> bool:
    if ";" not in req:
        return True
    try:
        from packaging.requirements import InvalidRequirement, Requirement
    except ImportError:
        return True
    try:
        marker = Requirement(req).marker
        return marker is None or marker.evaluate()
    except (InvalidRequirement, ValueError, KeyError):  # unparseable: keep reporting it
        return True


def installed_in_selected_environment(requirements: list[str]) -> bool:
    """Whether every one of *requirements* is in the dependency environment PM currently selects.

    Activation is a boot decision (``pm.environments.activate_dependencies``): a gateway or dashboard
    that was running when ``hermes plugins enable`` committed a new generation keeps the old one. A
    requirement it cannot import that the selected generation carries therefore needs a restart, not
    a repair. False when unknown."""
    try:
        from pm.environments import selected_venv, site_packages
        from pm.paths import repo_root

        site = str(site_packages(selected_venv(repo_root())))
        return bool(requirements) and all(_dist_installed(req, [site]) for req in requirements)
    except (OSError, RuntimeError, ValueError):  # unreadable or invalid selection record
        return False

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
