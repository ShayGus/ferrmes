# Copied from Hermes Agent v1.0.8, file hermes_cli/platform_actions.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Capability-gated platform action facade for plugins (#64176, action half).

Every verb returns a structured result dict — ``{"ok": True, ...}`` on success, ``{"ok": False,
"error": <code>, "detail": <str>}`` on failure — and never raises into hook dispatch.
"""

from __future__ import annotations

import logging

logger = logging.getLogger(__name__)
ACTIONS_CONTRACT_VERSION = 1
CAPABILITY_ID = "gateway.platform_actions"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
