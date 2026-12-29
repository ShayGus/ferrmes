# Copied from Hermes Agent v1.0.8, file pm/receipt.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Receipt engine for PM and update operations.

Every pm venv sync — startup, plugin install, update rebuild — and every
``hermes update`` writes its receipt through this module into
``<HERMES_HOME>/logs/update_receipts/`` (root home for updates) under one
shared lock (``.pm-write.lock``) and one atomic writer/rotator.

Two pointer files separate general PM status from update history:
- ``latest.json`` — the newest operation of ANY kind (PM sync, plugin check,
  ``pm update``, or ``hermes update``), read by ``hermes pm status`` and
  Desktop ``hermes:sync-status``.
- ``latest-update.json`` — the newest ``hermes update`` receipt ONLY, read by
  the dashboard, fleet catch-up, and serve-obligation readers. PM syncs and
  plugin checks never touch ``latest-update.json``.

The in-flight receipt lives in a ContextVar, not a module global: the
sync cadence and dependency preparation can overlap across threads, and a
shared global lets one run's begin/finalize clobber another's record.

Two hazards of ContextVar state are handled explicitly:
- Copied contexts (``contextvars.copy_context()``, asyncio.to_thread)
  share the SAME dict object — so every record_* COPY-ON-WRITES: it
  deep-copies, mutates the copy, and re-sets it in the current context.
  A child task records into its own copy; the parent's receipt is
  untouched.
- A nested ``begin`` in the same context would silently drop the outer
  receipt. ``begin`` therefore returns the ContextVar token; passing it
  to ``finalize(..., token=...)`` restores the OUTER receipt instead of
  discarding it. The ambient no-token begin→finalize stays as-is (the
  existing linear consumers — pm sync, the plugin-check cadence).

Correlation: ``begin`` stamps the receipt with the ambient update
correlation id (derived from the open update receipt's own identity in
the same context). ``finalize`` files the finished receipt under that
id in a per-context map, and the updater embeds only the entry carrying
ITS OWN id (``last_for_update``), never latest.json — a sync that
finished before the update began, a standalone sync, or one from a
concurrent thread cannot be misattributed to it, and a nested update's
sync never displaces the outer update's entry.
"""

from __future__ import annotations

import contextvars
import copy
from datetime import datetime, UTC
from typing import Any, Optional

# Scoped current receipt — per-context (threads get their own via
# context isolation), same pattern as agent/context_compressor's pin.
_current: contextvars.ContextVar[Optional[dict[str, Any]]] = contextvars.ContextVar(
    "pm_receipt_current", default=None
)


def _utc_now_iso() -> str:
    return datetime.now(UTC).isoformat()


def _record(mutate) -> None:
    """Copy-on-write record: the ContextVar may be shared with copied
    contexts, so mutate a deep copy and re-set it in THIS context only."""
    current = _current.get()
    if current is None:
        return
    updated = dict(current)
    mutate(updated)
    _current.set(copy.deepcopy(updated))


def record_warning(message: str) -> None:
    """Record a warning surfaced to the user during this sync — a warning
    that reached the operator's eyes must reach the receipt too."""
    _record(
        lambda r: r.update(
            warnings=[*r.get("warnings", []),
                      {"message": str(message), "at": _utc_now_iso()}]
        )
    )

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
