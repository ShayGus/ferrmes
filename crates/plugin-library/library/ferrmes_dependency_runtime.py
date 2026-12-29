"""Overlay dependency generations without changing the program folder's interpreter."""

from pathlib import Path
import os
import sys

from hermes_cli._early_recovery import (
    _EARLY_CORE_INSTALL_MAX_ATTEMPTS, _claim_recovery_lock, _count_failed_attempt, _missing_environment,
    _read_marker_attempts)
from hermes_cli.runtime_state import lease_generation, recover_publication, runtime_lock
from hermes_cli.venv_sync import collect_superseded_generations
from pm.environments import (
    _foreign_python, _publication_may_expose_plugin_code, _skip_foreign_environment, _warn_publication_recovery_failure,
    base_venv, committed_venv, install_state_dir, install_state_permission_message, named_install_state_dir, site_packages,
    venv_bin_dir,
)

_ROOT = None
_SELECTED = None


def boot_separate_python():
    executable = Path(sys.executable).resolve()
    # PyO3 advertises the separate Python as sys.executable too. It selects after resolving --profile.
    if executable != Path("/proc/self/exe").resolve():
        return
    boot(executable.parents[2])


class UnusablePackages(Exception):
    """The program cannot start with the packages of its plugins. The text is complete."""


def start(root):
    """Finish or repair what a stopped or damaged installation left, and take the packages of the plugins.

    Hermes: the end of hermes_bootstrap.py. There, `hermes pm repair` is the way out.
    """
    try:
        recover_if_needed(root)
        boot(root)
    except (RuntimeError, OSError) as exc:
        if isinstance(exc, PermissionError) and (message := install_state_permission_message(root, exc)):
            raise UnusablePackages(message) from exc
        raise UnusablePackages(f"{exc}; {way_out(root)}") from exc


def way_out(root):
    return f"to start without the packages of the plugins, move the folder {install_state_dir(root)} away"


def recover_if_needed(root):
    """Build a lost environment again from its recorded packages. After three failures, only `way_out` is left.

    Hermes: hermes_cli/_early_recovery.py, and `repair_dependencies` in pm/recovery.py. The markers of its updater and the
    first environment of its desktop program are not here.
    """
    if named_install_state_dir() is not None or not (root / "pyproject.toml").is_file():
        return
    marker = install_state_dir(root) / ".repair-incomplete"
    if not (marker.is_file() or _missing_environment(root)) or (lock := _claim_recovery_lock(root)) is None:
        return
    try:
        # Another start can finish between the look and the lock.
        if not marker.is_file():
            if not _missing_environment(root):
                return
            marker.write_text('{"attempts": 0}', encoding="utf-8")
        if _read_marker_attempts(marker) >= _EARLY_CORE_INSTALL_MAX_ATTEMPTS:
            print(f"ferrmes: automatic dependency repair retry limit reached; {way_out(root)}", file=sys.stderr)
            return
        print("ferrmes: repairing the recorded dependency environment...", file=sys.stderr)
        from ferrmes_plugin_dependencies import repair

        repair(root)
        marker.unlink(missing_ok=True)
        print("ferrmes: dependency environment repaired", file=sys.stderr)
    except Exception as exc:
        if isinstance(exc, PermissionError) and install_state_permission_message(root, exc):
            raise
        _count_failed_attempt(marker)
        print(f"ferrmes: dependency repair failed: {exc}; {way_out(root)}", file=sys.stderr)
    finally:
        os.close(lock)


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
        # The collector starts with the unfinished change too, so it must not meet one that cannot be finished.
        collect = held
        if held:
            try:
                recover_publication(root)
            except RuntimeError as exc:
                if _publication_may_expose_plugin_code(root):
                    raise
                _warn_publication_recovery_failure(root, exc)
                collect = False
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
        return _skip_foreign_environment(root, selected, built)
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
    if collect:
        collect_superseded_generations(root)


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
