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
