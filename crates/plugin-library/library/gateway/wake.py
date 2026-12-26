# Copied from Hermes Agent v1.0.8, file gateway/wake.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Wake an existing agent session from a background completion event. Push-capable adapters
(``supports_async_delivery``) get a synthetic ``MessageEvent(internal=True)`` via handle_message;
stateless adapters (API server) would run that under a ``build_session_key()`` key that never
matches the raw ``X-Hermes-Session-Id`` real turns use (invisible parallel session), so we self-POST
``/v1/chat/completions`` with the raw id header to resume the REAL session. Exception:
async-delegation completions: the CLIENT owns the next turn, so they are never self-POSTed as a
new ``role=user`` prompt (could cross a pending human-confirmation gate); instead
``persist_delegation_delivery`` writes a durable DELIVERY row (``display_kind=
"async_delegation_complete"``, read by TUI/desktop pollers). Failures RAISE (after bounded retries
on transient errors) so callers can rewind cursors / retry instead of silently losing the event."""

from __future__ import annotations

from typing import Optional


class WakeNotAccepted(RuntimeError):
    """No adapter admission: retry without treating a healthy chat as dead. ``reason`` is the
    store's refusal code when the session authority refused it, ``runtime_draining`` when the
    adapter path refused it during a drain (None: the adapter did not accept);
    ``permanent`` is set once the refusal is proven final (``refusal_proven_permanent``)."""

    def __init__(self, message: str = "internal wake not accepted by adapter", *, reason: Optional[str] = None):
        super().__init__(message)
        self.reason = reason
        self.permanent = False

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
