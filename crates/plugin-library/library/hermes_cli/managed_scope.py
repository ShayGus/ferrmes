# Copied from Hermes Agent v1.0.8, file hermes_cli/managed_scope.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Managed scope — IT-pushed, user-immutable config & env layer.

DISTINCT from ``hermes_cli.config.is_managed()`` / ``HERMES_MANAGED`` (a coarse package-manager
write-lock that blocks all mutation); this layer injects specific immutable values. The two are
independent and may coexist. v1 enforcement is filesystem permissions only (see
``docs/design/managed-scope.md`` §7); ``get_managed_dir()`` is the single seam for adding
macOS / Windows native locations later.
"""

from __future__ import annotations

import copy
import logging
import os
import threading
from pathlib import Path
from typing import Optional
from utils import file_cache_version
from hermes_cli.profile_env import load_env_file
from hermes_platform.host.facts import os_family

logger = logging.getLogger(__name__)


def default_managed_dir(platform: str) -> Optional[Path]:
    """``/etc/hermes`` on POSIX. None on Windows (``platform`` is ``sys.platform``'s value): there
    that path is ``<drive>:\\etc\\hermes``, a folder any local account may create, so it says nothing
    about who wrote it; IT sets ``HERMES_MANAGED_DIR`` instead. Other-platform locations belong ONLY here."""
    return None if platform == "win32" else Path("/etc/hermes")


_DEFAULT_MANAGED_DIR = default_managed_dir(os_family())
_CACHE_LOCK = threading.Lock()
_ENV_CACHE: dict[str, tuple] = {}


def _under_pytest() -> bool:
    """True inside the test suite: ignore the system ``/etc/hermes`` so a real managed scope on a
    dev/CI box can't leak policy into the suite. An explicit ``HERMES_MANAGED_DIR`` still wins."""
    return "PYTEST_CURRENT_TEST" in os.environ


def get_managed_dir() -> Optional[Path]:
    """Resolve the managed-scope directory, or None when no scope is present.

    Priority: ``$HERMES_MANAGED_DIR`` (IT-only bootstrap override; never persisted to any .env;
    honored only when non-empty AND the directory exists), then ``/etc/hermes`` when it exists
    (``default_managed_dir``: none on Windows). A missing directory resolves to None — the common
    case, so it must be cheap + side-effect-free.
    """
    override = os.environ.get("HERMES_MANAGED_DIR", "").strip()
    if override:
        p = Path(override)
    elif _under_pytest() or _DEFAULT_MANAGED_DIR is None:
        return None
    else:
        p = _DEFAULT_MANAGED_DIR
    return p if p.is_dir() else None


def _raise_if_managed_dir_unreadable() -> None:
    """For strict loads that found no scope: ``Path.is_dir`` also says False when the stat fails,
    which must not read as "no managed scope"."""
    override = os.environ.get("HERMES_MANAGED_DIR", "").strip()
    path = Path(override) if override else _DEFAULT_MANAGED_DIR
    if path is None or (not override and _under_pytest()):
        return
    try:
        path.stat()
    except (FileNotFoundError, NotADirectoryError):
        return


def _cached_read(path: Path, cache: dict[str, tuple], parse, *, strict: bool = False):
    """Shared stat-signature-keyed read; returns a deepcopy of the parsed value.

    ``None`` when the file is absent or fails to parse (fail-open). A parse failure is logged
    LOUDLY — the admin needs to know their policy isn't applied — but never raises, so a malformed
    managed file can't brick startup. *strict* re-raises read/parse failures (only a missing file is
    absent) for a security gate that must fail closed instead.
    """
    try:
        st = path.stat()
    except FileNotFoundError:
        return None  # absent
    except OSError:
        if strict:
            raise
        return None
    key = file_cache_version(path, st)
    path_key = str(path)
    from hermes_cli.config_backend import versioned_cache_value

    with _CACHE_LOCK:
        cached = versioned_cache_value(cache, path_key, key)
        if cached is not None:
            return copy.deepcopy(cached)
    try:
        parsed = parse(path)
    except Exception as exc:
        if strict:
            raise
        logger.warning(
            "managed scope: failed to parse %s: %s — IGNORING this managed file. "
            "Admin policy from this file is NOT being applied. Fix and restart.",
            path, exc)
        return None
    with _CACHE_LOCK:
        cache[path_key] = (*key, copy.deepcopy(parsed))
    return parsed


def _load_managed_file(name: str, cache: dict[str, tuple], parse, *, strict: bool = False) -> dict:
    managed_dir = get_managed_dir()
    if managed_dir is None:
        if strict:
            _raise_if_managed_dir_unreadable()
        return {}
    parsed = _cached_read(managed_dir / name, cache, parse, strict=strict)
    if isinstance(parsed, dict):
        return parsed
    if strict and parsed is not None:
        raise ValueError(f"managed {name}: the top level must be a mapping")
    return {}


def load_managed_env() -> dict[str, str]:
    """Parsed managed .env (KEY=VALUE), or {} when absent (fail-open)."""
    return _load_managed_file(".env", _ENV_CACHE, _parse_managed_env)


def _parse_managed_env(path: Path) -> dict[str, str]:
    path.read_text(encoding="utf-8-sig")  # load_env_file swallows decode errors; an admin file must fail LOUD
    return load_env_file(path)


def is_env_managed(name: str) -> bool:
    """True if the env var name is pinned by the managed .env layer."""
    return name in load_managed_env()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
