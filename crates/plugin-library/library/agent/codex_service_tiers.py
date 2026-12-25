# Copied from Hermes Agent v1.0.8, file agent/codex_service_tiers.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Account-scoped speed and Daybreak metadata from the existing authenticated Codex catalogue.

Unknown discovery preserves the requested tier. Only an explicit advertised tier
list permits a downgrade; response echoes never drive selection or retries.
Daybreak is the opposite: it is requested only when the catalog explicitly lists it.
"""

from __future__ import annotations

DAYBREAK_PROGRAM = "daybreak_blue"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
