"""Overlay dependency generations without changing the program folder's interpreter."""

from pathlib import Path
import os
import sys

from hermes_cli.runtime_state import collect_generations, lease_generation, recover_publication, runtime_lock
from pm.environments import (
    base_venv, committed_venv, install_state_dir, named_install_state_dir, site_packages, venv_bin_dir, venv_python_version,
)

_ROOT = None
_SELECTED = None


def boot_separate_python():
    executable = Path(sys.executable).resolve()
    # PyO3 advertises the separate Python as sys.executable too. It selects after resolving --profile.
    if executable != Path("/proc/self/exe").resolve():
        return
    boot(executable.parents[2])


def boot(root):
    """Select a dependency generation with the same interpreter and standard library."""
    global _ROOT, _SELECTED
    if _ROOT is not None:
        return
    _ROOT = root = Path(root).resolve()
    if named_install_state_dir() is not None or not install_state_dir(root).is_dir():
        return
    with runtime_lock(root) as held:
        if held:
            recover_publication(root)
        selected = committed_venv(root)
        if selected is None:
            return
        release = lease_generation(selected)
        while not held and (current := committed_venv(root)) not in (None, selected):
            release()
            selected = current
            release = lease_generation(current)
    if (version := venv_python_version(selected)) != sys.version_info[:2]:
        release()
        raise RuntimeError(f"dependency environment uses Python {version}, not {sys.version_info[:2]}")
    import site

    base, packages = site_packages(base_venv(root)), site_packages(selected)
    if not packages.is_dir():
        release()
        raise RuntimeError(f"dependency environment has no site-packages: {packages}")
    sys.path[:] = [entry for entry in sys.path if Path(entry).resolve() != base.resolve()]
    site.addsitedir(str(packages))
    sys.path.remove(str(packages))
    sys.path.insert(0, str(packages))
    _use_commands(root, selected, packages)
    _SELECTED = selected
    if held:
        collect_generations(root)


def _use_commands(root, selected, packages):
    binaries = str(venv_bin_dir(base_venv(root))), str(venv_bin_dir(selected))
    os.environ["PATH"] = os.pathsep.join([*binaries, os.environ.get("PATH", "")])
    os.environ["PYTHONPATH"] = os.pathsep.join([str(root), str(packages)])
    os.environ.pop("VIRTUAL_ENV", None)


def selected_site():
    # The generation belongs to the process's launch root. Discovery temporarily overrides HOME
    # for each profile, including profiles reached through links.
    from ferrmes_library import HOME

    token = HOME.set(None)
    try:
        selected = committed_venv(_ROOT) if _ROOT is not None else None
        return site_packages(selected) if selected is not None else None
    finally:
        HOME.reset(token)


def adopt():
    from ferrmes_library import HOME
    from pm.environments_adopt import adopt_published

    global _SELECTED
    if _ROOT is None:
        return False
    token = HOME.set(None)
    try:
        with runtime_lock(_ROOT) as held:
            if not held:
                return False
            recover_publication(_ROOT)
            selected = committed_venv(_ROOT)
            if selected is None or not adopt_published(_ROOT):
                return False
            if _SELECTED is None:
                _use_commands(_ROOT, selected, site_packages(selected))
            _SELECTED = selected
            return True
    finally:
        HOME.reset(token)
