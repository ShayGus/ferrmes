# Copied from Hermes Agent v1.0.8, file approval/clarify_gateway.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Gateway-side clarify primitive (blocking event-based queue). The agent runs on a worker
thread while the event loop handles the user's reply, so a pending clarify is stored
module-level (same shape as ``approval.gate``) and the agent thread blocks on an ``Event``
until an adapter button callback or the gateway text-intercept resolves it, or the timeout
fires. Adapters render inline buttons (an "Other" row flips the entry into text-capture
mode) or a numbered-list text fallback."""

from __future__ import annotations

SKIPPED = "\x00skipped"
CANCELLED = "\x00cancelled"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
