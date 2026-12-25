# Copied from Hermes Agent v1.0.8, file hermes_cli/config_store.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Single layered read/write API for a Hermes profile's ``config.yaml`` (#151791 Steps 5 & 6).

Replaces the scattered top-level read functions (``load_config``, ``load_config_readonly``,
``read_raw_config``, ``read_raw_config_readonly``, ``load_user_config_effective``,
``load_user_config_raw_last_good``, ``require_readable_config_before_write``, and
``read_user_config_raw``) and ad-hoc key-level ``load_config → mutate → save_config`` writes
with one per-home :class:`ConfigStore`.

Existing top-level functions remain as thin compatibility facades delegating here so callers
across the codebase keep working unchanged while new code (and post-move cleanups) target
``ConfigStore`` directly.
"""

from __future__ import annotations

from enum import Enum


class ConfigLayer(str, Enum):
    """Which projection of ``config.yaml`` to read."""

    RAW = "raw"
    """User ``config.yaml`` as written: no defaults, no ``${VAR}`` expansion, no managed overlay."""

    EFFECTIVE = "effective"
    """User ``config.yaml`` → ``${VAR}`` expansion → managed overlay → model-key canonicalization (no defaults)."""

    MERGED = "merged"
    """``DEFAULT_CONFIG`` ← user ``config.yaml`` → ``${VAR}`` expansion → managed overlay → canonicalized."""


class OnReadError(str, Enum):
    """How :meth:`ConfigStore.read` reacts to an unreadable, unparseable, or non-mapping file."""

    RECOVER = "recover"
    """Serve last-known-good (in-process → ``backups/config/*.good.*`` → defaults or ``{}``)."""

    RAISE = "raise"
    """Fail closed: raise on unreadable, unparseable, or non-mapping ``config.yaml``."""

    EMPTY = "empty"
    """Return ``{}`` / ``FailedConfigRead`` on missing or unparseable raw files (legacy ``read_raw_config``)."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
