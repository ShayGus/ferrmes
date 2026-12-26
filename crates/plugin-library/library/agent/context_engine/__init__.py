# Copied from Hermes Agent v1.0.8, file agent/context_engine/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
from .contract import (
    MEMORY_CONTEXT_MAX_CHARS,
    CompactionEnded,
    CompactionProgressText,
    CompactionStarted,
    ContextEngine,
    ContextOwner,
    EngineHost,
    MessageView,
    OwnerRole,
    SnapshotValue,
    TurnSnapshot,
    automatic_compaction_status_message,
    message_snapshot,
    row_snapshot,
)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
