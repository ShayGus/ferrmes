# Copied from Hermes Agent v1.0.8, file tools/connectors/gateway/names.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Codec for model-facing connector tool names.

Compose and parse bridge names only here. The composed-name collision resolves prefixed vendor slugs first everywhere.
"""

from __future__ import annotations

CONNECTOR_NAME_PREFIX = "connectors__"
# Planner sentinel, not a callable connector name.
CONNECTOR_BATCH_SENTINEL = "connectors__execute"


def is_connector_name(name: object) -> bool:
    """Prefix match only; malformed names are rejected by the parser."""
    return isinstance(name, str) and name.startswith(CONNECTOR_NAME_PREFIX)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
