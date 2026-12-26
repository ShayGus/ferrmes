# Copied from Hermes Agent v1.0.8, file agent/conversation_compression.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Context compression: feasibility probe, warning replay, compress, image fix.

Thread-safety contract for extension points: with ``compression.context_timeout_seconds > 0`` (default) the
whole pass, context engines and memory providers included, runs on a pooled daemon thread. Calls may arrive
on any pooled thread (never rely on thread-affinity/locals); the message list is a private deep snapshot
(in-place mutation is invisible to the live conversation unless the pass commits); state is published ONLY
on an admitted :class:`CompressionCommitFence` commit (work still running after a host timeout is discarded);
one pass per session at a time (durable lock) but sessions run concurrently, so shared engines must be thread-safe.
"""

from __future__ import annotations

from typing import Any, Optional
from agent.context_engine.host import PENDING_CONTEXT_ENGINE_NOTIFICATION, DeferredEngineNotice
from agent.conversation_compression_scaffolding import _message_text


def _extract_steer_text_from_message(message: Any) -> Optional[str]:
    """Extract the inner user text from a steer marker, or None."""
    from session_rules.turns import steer_marker_text
    return steer_marker_text(_message_text(message))


def finalize_context_engine_compression_notification(agent: Any, *, committed: bool) -> bool:
    """Emit or discard a deferred notification; repeated calls are no-ops."""
    pending = getattr(agent, PENDING_CONTEXT_ENGINE_NOTIFICATION, None)
    setattr(agent, PENDING_CONTEXT_ENGINE_NOTIFICATION, None)
    return pending.settle(committed) if isinstance(pending, DeferredEngineNotice) else False

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
