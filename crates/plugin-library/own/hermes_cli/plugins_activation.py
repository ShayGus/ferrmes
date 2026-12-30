def _gateway_present():
    # A ferrmes gateway holds flock for its lifetime and does not install a service.
    import fcntl
    from pathlib import Path

    from hermes_constants import get_default_hermes_root, get_hermes_home

    for home in {Path(get_hermes_home()).resolve(), Path(get_default_hermes_root()).resolve()}:
        try:
            with (home / "gateway.lock").open("r+b") as handle:
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except (BlockingIOError, PermissionError):
            return True
        except FileNotFoundError:
            continue
    return False


# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def dependency_restart_hint(missing, processes):
    """What to do when a running program cannot import the packages of a plugin. Hermes names `hermes pm repair`."""
    from hermes_cli.plugins_activation import _RESTART_LINES
    from hermes_cli.plugins_loader import installed_in_selected_environment

    deps, restart = ", ".join(missing), "\n".join(_RESTART_LINES[process] for process in processes)
    if installed_in_selected_environment(missing):
        return (f"Its Python dependencies ({deps}) were installed after the running gateway or dashboard "
                "started, and a running process never switches dependency environments. Restart them to "
                f"load the plugin:\n{restart}")
    return (f"Its Python dependencies ({deps}) are not installed. Install the plugin again with "
            f"`ferrmes plugins install --force`, then restart:\n{restart}")
