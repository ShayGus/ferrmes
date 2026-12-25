# Copied from Hermes Agent v1.0.8, file gateway/session_persistence.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""SessionStore storage plumbing: per-profile storage interface handle resolution and the routing-index
load/save paths (state.db gateway_routing primary, sessions.json legacy mirror). Mixin split out of
``gateway/session.py``; bound onto ``SessionStore`` via the MRO."""

from __future__ import annotations

# "Nothing pinned" sentinel: lets the resolvers tell "resolve from the active scope" from a deliberate
# ``store._db = x`` (a store handle the readers use as is, or None for the JSONL fallback).
_DB_UNPINNED = object()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
