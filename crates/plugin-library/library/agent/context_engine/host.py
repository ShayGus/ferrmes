# Copied from Hermes Agent v1.0.8, file agent/context_engine/host.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The host half of the context engine contract: the agent an engine serves and the compaction attempts it hears."""

import logging
from collections.abc import Callable
from dataclasses import dataclass
from typing import Protocol
from .contract import CompactionEnded, CompactionStarted, ContextEngine, EngineHost

PENDING_CONTEXT_ENGINE_NOTIFICATION = "_pending_context_engine_compression_notification"
logger = logging.getLogger(__name__)


class EngineOwner(Protocol):
    """The agent fields the host reads to describe an engine's owner."""

    model: str
    provider: str
    api_mode: str
    base_url: str
    quiet_mode: bool
    session_id: str | None
    platform: str | None
    context_compressor: object
    _parent_session_id: str | None
    _delegate_depth: int
    _memory_write_origin: str
    _context_engine_host: EngineHost | None
    _pending_context_engine_compression_notification: "DeferredEngineNotice | None"


@dataclass(frozen=True, slots=True)
class EngineAttempt:
    engine: ContextEngine
    started: CompactionStarted

    def finish(self, committed: bool, session_id: str) -> None:
        _deliver(self.engine, CompactionEnded(self.started, committed, session_id))


def _deliver(engine: ContextEngine, event: CompactionStarted | CompactionEnded) -> None:
    try:
        match event:
            case CompactionStarted():
                engine.on_compaction_started(event)
            case CompactionEnded():
                engine.on_compaction_ended(event)
    except Exception:
        logger.warning("context engine %s failed on %s", engine.name, type(event).__name__, exc_info=True)


@dataclass(slots=True)
class DeferredEngineNotice:
    """A committed compaction's engine notices, held until a manual host's own history transaction settles."""

    agent: EngineOwner
    notify: Callable[[], bool] | None = None
    attempt: EngineAttempt | None = None

    def settle(self, committed: bool) -> bool:
        try:
            return committed and self.notify is not None and self.notify()
        finally:
            if self.attempt is not None:
                self.attempt.finish(committed, self.agent.session_id or "")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
