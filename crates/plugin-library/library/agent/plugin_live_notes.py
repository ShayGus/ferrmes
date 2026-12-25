# Copied from Hermes Agent v1.0.8, file agent/plugin_live_notes.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Tell an open chat about a plugin that went live while it runs, once, without breaking its cache.

An install from any surface (the onboarding plugins card, Settings, ``hermes plugins install`` with a
serve backend) makes the plugin's MCP tools and skills usable in this profile's open chats at once
(``hermes_cli.plugins_activation.load_and_go_live``) and queues the notice here, one per plugin key: a
second install or update of the same plugin replaces its notice. The notice rides the next tool result
of the running turn (``agent/tool_executor.py``), after its content: a new row not yet flushed, so no
cached byte moves. When no tool runs again this turn, the next user message carries it instead
(``agent/turn_context.py::_merge_gateway_notes``). Either way it is popped, so it is delivered once.
"""

from __future__ import annotations

import threading
from typing import Any

_QUEUED = "_plugin_live_notes"
# The install RPC thread queues while the agent thread delivers.
_LOCK = threading.Lock()


def _queued(agent: Any) -> dict[str, str]:
    notes = getattr(agent, _QUEUED, None)
    return notes if isinstance(notes, dict) else {}


def queue_plugin_notice(agent: Any, plugin_key: str, note: str) -> None:
    """Queue ``note`` for ``agent``'s next tool result or user turn; it replaces this plugin's older one."""
    with _LOCK:
        notes = {key: text for key, text in _queued(agent).items() if key != plugin_key}
        notes[plugin_key] = note
        setattr(agent, _QUEUED, notes)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
