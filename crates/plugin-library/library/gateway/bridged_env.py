# Copied from Hermes Agent v1.0.8, file gateway/bridged_env.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Ownership markers of the YAML -> env bridge (``gateway.platforms._shared.yaml_env_setter``).

Stdlib only: the subprocess env builders (``terminal_backends.local``) read these on the
post-update restart path, which must import nothing heavy (``hermes_cli.update_cmd_commit``), and
``launch_secret_scope`` follows them from a remote config backend's cold token fetch, where importing
``gateway.platforms`` would read config.
"""

from __future__ import annotations

import hashlib
import os
from typing import Any, Optional

BRIDGED_ENV_MARKER_PREFIX = "HERMES_BRIDGED_"


def bridged_env_digest(value: Optional[str]) -> Optional[str]:
    """What a marker stores for *value* (None stays None, so an unset name never matches)."""
    return None if value is None else "sha256:" + hashlib.sha256(value.encode("utf-8")).hexdigest()


def bridged_text(value: Any) -> str:
    """The text the bridge exports for a YAML *value* (lists comma-joined)."""
    return ",".join(str(v) for v in value) if isinstance(value, list) else str(value)


def check_bridged_env(name: str, value: Any) -> None:
    """Raise what ``yaml_env_setter``'s writes of *value* to *name* and its marker would, exporting
    nothing: the same text and marker digest, encoded as ``os.environ`` encodes them, then ``putenv``'s
    checks (a NUL in a name or value, an empty name or one with ``=``). ``set_env`` runs it before any
    early return, so whether a YAML value fails the load does not depend on this process's environment;
    the read-only watchdog reader runs it in place of ``set_env``, here so that reader imports no
    ``gateway.platforms`` (which reads config in the active home, another account's for a system unit)."""
    if value is None:
        return
    bridged = bridged_text(value)
    for key, text in ((name, bridged), (BRIDGED_ENV_MARKER_PREFIX + name, bridged_env_digest(bridged) or "")):
        # os.environ's own encoding (bytes on POSIX, str on Windows); latin-1 maps each byte 1:1.
        encoded_key, encoded = (raw.decode("latin-1") if isinstance(raw, bytes) else raw
                                for raw in (os.environ.encodekey(key), os.environ.encodevalue(text)))
        if "\0" in encoded_key or "\0" in encoded:
            raise ValueError("embedded null byte")
        if not encoded_key or "=" in encoded_key:
            raise ValueError("illegal environment variable name")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
