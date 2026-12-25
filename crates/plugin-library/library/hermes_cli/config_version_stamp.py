# Copied from Hermes Agent v1.0.8, file hermes_cli/config_version_stamp.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The config schema-version stamp: raw reads of ``_config_version`` from config.yaml.

Split out of :mod:`hermes_cli.config` (code-health size ratchet); ``hermes_cli.config``
late-imports these and re-exports them, and :mod:`scripts.docker_config_migrate` reads the
raw stamp directly. ``_coerce_config_version`` stays module-private here.
"""

from __future__ import annotations

from hermes_cli.config_defaults import DEFAULT_CONFIG


def _coerce_config_version(value) -> int:
    """Return a safe integer config version, treating invalid values as legacy."""
    if isinstance(value, bool):
        return 0
    try:
        version = int(value)
    except (TypeError, ValueError):
        return 0
    return max(version, 0)


def newer_stamp_message(stamp: int) -> str:
    """Why a config stamped *stamp* by a newer build gets no migration."""
    latest = _coerce_config_version(DEFAULT_CONFIG.get("_config_version", 1)) or 1
    return (f"config.yaml is at version {stamp}, written by a newer Hermes (this build knows up to "
            f"{latest}). No migration runs on it, so this build does not rewrite settings the newer one "
            "wrote. Update Hermes to migrate it.")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
