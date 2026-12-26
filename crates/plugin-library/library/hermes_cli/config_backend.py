# Copied from Hermes Agent v1.0.8, file hermes_cli/config_backend.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Where the user config layer lives: the ``ConfigBackend`` seam (config-config design §4.1, D10/D11).

Every read and write of a profile's user ``config.yaml`` goes through the backend returned by
:func:`get_config_backend` (``scripts/check_config_yaml_readers.py`` and
``scripts/check_config_yaml_writers.py`` reject direct file access elsewhere). The key per call is
the hermes home (profile): one multiplexed process serves N profiles, and every config cache
already keys on the config path, so a backend keeps per-home state.

:class:`FileBackend` (the default) is today's behaviour byte for byte:
the version is the ``file_signature`` stat tuple, reads are ``open`` + ``fast_safe_load`` and raise
exactly what those raise (``FileNotFoundError`` for an absent file, ``OSError``, YAML errors), and
writes are the ruamel round-trip writers in ``utils``. Callers keep their own error handling, so a
backend whose layer always exists simply never takes the "no file" branches. Every other kind
(``HERMES_CONFIG_BACKEND=<kind>``, e.g. ``remote``) is the package ``plugins/config_backends/<kind>/``,
whose ``get_backend()`` returns the instance; this module names no backend beyond that.

The managed scope (``/etc/hermes``) is NOT a backend concern: it stays an overlay applied on top of
whatever user layer the backend returns.
"""

from __future__ import annotations

import contextlib
import os
import threading
from pathlib import Path
from typing import Any, Mapping, Optional

CONFIG_FILENAME = "config.yaml"


class ConfigBackendUnavailable(SystemExit):
    """The selected backend cannot serve config. A ``SystemExit`` on purpose: many config readers
    fail open with ``except Exception`` → defaults, and serving defaults instead of the selected
    backend's config is exactly the silent failure this must not become."""


class ConfigWriteError(RuntimeError):
    """A config write the backend refused or could not complete; nothing was changed. ``code`` is
    a machine code (the plane's ``error`` for a remote refusal)."""

    def __init__(self, message: str, *, code: str = "config_write_failed") -> None:
        super().__init__(message)
        self.code = code


def user_config_ignored() -> bool:
    """``--ignore-user-config`` / ``HERMES_IGNORE_USER_CONFIG=1``."""
    return os.environ.get("HERMES_IGNORE_USER_CONFIG") == "1"


class ConfigIgnoredError(ConfigWriteError):
    """A config write while :func:`user_config_ignored`."""

    def __init__(self) -> None:
        super().__init__("config.yaml is ignored in this run (--ignore-user-config, --safe-mode): "
                         "start Hermes without it to change settings", code="config_ignored")


def refuse_ignored_write() -> None:
    if user_config_ignored():
        raise ConfigIgnoredError()


def file_mode_manager(path: Path) -> str | None:
    """Use the config destination, not the launcher, for cross-profile writes."""
    from hermes_cli.profile_env import is_process_home
    from hermes_constants import get_hermes_home, get_managed_system
    # A backup or staging directory is not itself a profile home.
    home = path.parent if path.name == CONFIG_FILENAME else get_hermes_home()
    return get_managed_system(home, use_process_env=is_process_home(home))


_WRITE_LOCK_HOLDERS: dict[str, threading.local] = {}
_WRITE_LOCK_GUARD = threading.Lock()


@contextlib.contextmanager
def path_write_lock(target_path: Path, label: str = "environment"):
    """Serialize a local read-modify-write. Order: CONFIG_MUTATION_LOCK → _CONFIG_LOCK → config → env.

    Each canonical lock file has its own reentrancy tracker: a nested save may target another profile.
    """
    from hermes_cli.auth import _file_lock
    from hermes_cli.auth_store_paths import _resolved_key, store_lock_path
    from pm.filesystem import lock_matches_path

    for _ in range(3):
        lock_path = store_lock_path(target_path, append_suffix=True)
        key = _resolved_key(lock_path)
        with _WRITE_LOCK_GUARD:
            holder = _WRITE_LOCK_HOLDERS.setdefault(key, threading.local())
        message = f"Timed out waiting for the {label} file lock ({target_path})"
        with _file_lock(lock_path, holder, 15.0, message) as handle:
            # Publication can replace a symlink, or a directory swap can replace
            # the lock file without changing its canonical path.
            current = store_lock_path(target_path, append_suffix=True)
            if _resolved_key(current) == key and (handle is None or lock_matches_path(handle.fileno(), current)):
                yield
                return
    raise OSError(f"The {label} lock path kept changing ({target_path})")


def versioned_cache_entry(
    cache: Mapping[str, tuple[Any, ...]],
    path_key: str,
    cache_key: Optional[tuple[Any, ...]],
) -> Optional[tuple[Any, ...]]:
    """Payload tail after ``cache_key`` when ``cache[path_key]`` starts with ``cache_key``, else ``None``."""
    if cache_key is None:
        return None
    cached = cache.get(path_key)
    n = len(cache_key)
    if cached is None or cached[:n] != cache_key:
        return None
    return cached[n:]


def versioned_cache_value(
    cache: Mapping[str, tuple[Any, ...]],
    path_key: str,
    cache_key: Optional[tuple[Any, ...]],
) -> Any:
    """First payload item after ``cache_key`` when ``cache[path_key]`` starts with ``cache_key``, else ``None``."""
    payload = versioned_cache_entry(cache, path_key, cache_key)
    return payload[0] if payload is not None else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
