# Copied from Hermes Agent v1.0.8, file agent/session_source.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Session source vocabulary: the ``source`` label a session row carries, and which sources have a
person reading the turn as it runs. A leaf (its one import is the stdlib-only session context), so
the ``run_agent`` facade and its siblings import it directly."""

from __future__ import annotations

# Sources that label the human conversation an interactive UI transport hosts. A finite ``hermes chat -q`` /
# one-shot child spawned from such a session inherits HERMES_SESSION_SOURCE (the terminal tool bridges the
# session env into child processes) but is NOT that conversation: labelling it ``tui``/``desktop`` lists it
# in the TUI/WebUI pickers as a resumable chat and lets ``hermes -c`` in the TUI continue it (#112550).
# Automation sources (tool, a2a, ...) are inherited on purpose; a Kanban worker's descendants drop its
# gateway-only ``kanban`` label (delegation_context.scrub_kanban_env).
UI_TRANSPORT_SOURCES = frozenset({"tui", "desktop"})
# The owner's own local surfaces: the only sources that carry OpenAI Daybreak (agent.daybreak). It is the
# approved account's own access (no third-party or downstream use); a plugin session tagged ``telegram`` is
# someone else's chat even when a local backend builds its agent.
DAYBREAK_SOURCES = UI_TRANSPORT_SOURCES | {"cli"}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
