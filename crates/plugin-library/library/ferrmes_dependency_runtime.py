"""Overlay dependency generations without changing the program folder's interpreter."""

from pathlib import Path
import os
import sys

from hermes_cli.runtime_state import collect_generations, lease_generation, recover_publication, runtime_lock
from pm.environments import (
    _foreign_python, _publication_may_expose_plugin_code, _warn_publication_recovery_failure, base_venv, committed_venv,
    install_state_dir, installs_root, named_install_state_dir, site_packages, venv_bin_dir,
)

_ROOT = None
_SELECTED = None


def boot_separate_python():
    executable = Path(sys.executable).resolve()
    # PyO3 advertises the separate Python as sys.executable too. It selects after resolving --profile.
    if executable != Path("/proc/self/exe").resolve():
        return
    boot(executable.parents[2])


def start(root):
    """Finish what a stopped process left in this home, and take the packages of the plugins.

    Hermes finishes only the changes of its own checkout. ferrmes and Hermes share the plugins of a home, and ferrmes
    cannot know the checkout that wrote a journal, so it takes each one.
    """
    own = install_state_dir(root)
    for journal in sorted(installs_root().glob("*/publication.json")):
        if journal.parent != own:
            # The holder of the lock is at work and finishes its own journal. Like Hermes, a start waits ten seconds.
            with runtime_lock(journal.parent) as held:
                if held:
                    _recover(journal.parent)
    boot(root)


def _recover(project):
    try:
        recover_publication(project)
    except RuntimeError as exc:
        if _publication_may_expose_plugin_code(project):
            raise
        _warn_publication_recovery_failure(project, exc)


def boot(root):
    """Select a dependency generation with the same interpreter and standard library.

    Hermes: `activate_dependencies` in pm/environments.py.
    """
    global _ROOT, _SELECTED
    if _ROOT is not None:
        return
    _ROOT = root = Path(root).resolve()
    if named_install_state_dir() is not None or not install_state_dir(root).is_dir():
        return
    with runtime_lock(root) as held:
        if held:
            _recover(root)
        selected = committed_venv(root)
        if selected is None:
            return
        release = lease_generation(selected)
        while not held and (current := committed_venv(root)) not in (None, selected):
            release()
            selected = current
            release = lease_generation(current)
    if (built := _foreign_python(selected)) is not None:
        release()
        raise RuntimeError("the dependency environment is built for Python {}.{}, but this process runs Python {}.{}"
                           .format(*built, *sys.version_info[:2]))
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
