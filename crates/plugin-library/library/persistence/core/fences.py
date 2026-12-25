# Copied from Hermes Agent v1.0.8, file persistence/core/fences.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Authority fence counters for the persistence boundary.

The session authority fences runtime ownership with three counters: the store-wide authority epoch, the per-session mutation revision, and the per-session execution generation. Each is an opaque monotonic value minted by the backend: callers carry it back verbatim and never do arithmetic beyond equality. A stale counter is refused with :class:`persistence.FenceStale`.
"""

from __future__ import annotations

from typing import NewType

__all__ = ["AuthorityEpoch", "ExecutionGeneration", "SessionRevision"]
AuthorityEpoch = NewType("AuthorityEpoch", int)
SessionRevision = NewType("SessionRevision", int)
ExecutionGeneration = NewType("ExecutionGeneration", int)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
