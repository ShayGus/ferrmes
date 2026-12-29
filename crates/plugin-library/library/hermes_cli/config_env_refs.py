# Copied from Hermes Agent v1.0.8, file hermes_cli/config_env_refs.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Where a config ``${VAR}`` / ``${env:VAR}`` reference takes its value.

Profile secret scopes and multiplexing live in ``agent.secret_scope``, which the installer's tail
does not ship. A process that never loaded it has no scope bound and is not multiplexed, so its
refs read ``os.environ`` without importing it.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/config_env_refs.py.
# Hermes keeps the values of `.env` in the environment of the process, or in the scope of the profile, and looks there.
# The environment of ferrmes has only those of the home it started with, as they were at the start. So this reads the file
# of the active home, as the gateway does for its settings.
def _env_ref_lookup(name):
    """The value behind ``${VAR}`` or ``${env:VAR}`` in config.yaml, or None."""
    import os

    from hermes_cli.profile_env import load_env_file
    from hermes_constants import get_hermes_home

    values = load_env_file(get_hermes_home() / ".env")
    return values[name] if name in values else os.environ.get(name)
# ----------------------------------------------------------------------------------------------------

import os
from typing import Any, Mapping


def process_env_key(name: str) -> str:
    """Use the live environment's key codec for detached snapshots (uppercase on Windows)."""
    env = os.environ
    encode, decode = getattr(env, "encodekey", None), getattr(env, "decodekey", None)
    return decode(encode(name)) if encode is not None and decode is not None else name


def env_snapshot_current(snapshot: Mapping[str, Any]) -> bool:
    """Whether every ``${VAR}`` recorded in *snapshot* still resolves to the same value."""
    return all(_env_ref_lookup(k) == v for k, v in snapshot.items())

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
