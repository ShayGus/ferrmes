# Copied from Hermes Agent v1.0.8, file agent/message_sanitization.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Message and tool-payload sanitization helpers (pure; documented in-place mutation).

Walk OpenAI-format message lists and structured payloads, repairing or stripping
characters that would crash ``json.dumps`` in the OpenAI SDK or be rejected upstream.
``run_agent`` re-exports them for old imports.
"""

from __future__ import annotations

from session_rules.turns import coalesce_tool_call_id

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
