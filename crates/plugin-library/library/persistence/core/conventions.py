# Copied from Hermes Agent v1.0.8, file persistence/core/conventions.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cross-capability conventions: timestamps and the row-visibility vocabulary.

Timestamps: an instant crosses the persistence boundary as epoch seconds since 1970-01-01 UTC (``time.time()``), a float (an int only where a verb takes whole seconds, the ``after_ts`` and ``before_ts`` of ``search_messages``). Every record carries its instants that way (``started_at``, ``updated_at``, a message's ``timestamp``), and so does every verb input that names one (``at``, ``since_ts``, ``HeldMessage.timestamp``); no record field or verb parameter takes a ``datetime``. Two kinds of field are not instants: the process start time of an owner stamp (``OwnerStamp.started_at``, ``owner_started_at``), an integer the caller reads from its process, and the ISO-8601 text of a binding entry (``created_at``, ``updated_at``). The ``datetime`` helpers here are the decode side: :func:`ensure_utc` normalizes an aware ``datetime`` to UTC and rejects a naive one, and :func:`stored_instant` reads a stored cell as an aware-UTC ``datetime`` that a backend turns back into the epoch float its record carries. Ordering promises are always expressed over (timestamp, id) with the id as the deterministic backend-neutral tiebreaker.

Stored instants: a physical store with dynamic typing can hold a timestamp cell no instant decodes from (a TEXT cell, ``inf``/``nan``, or a garbage double salvaged from a damaged page). Reads degrade such a cell instead of failing the page: :func:`stored_instant` reads it as unset, and a required instant reads as :data:`UNTRUSTED_INSTANT`, with a WARNING naming the session so the corrupt row can be found. The trust window is the one ``hermes_cli/timefmt.py`` applies. Every backend decodes its stored row instants through this rule, the in-memory reference included, so a cell reads the same everywhere whatever route wrote it.

Row visibility: transcript rows have three observable states, and reads either see only ACTIVE rows or, with include_inactive semantics, all three. REWOUND and COMPACTION_ARCHIVED are both inactive but are distinct states; the distinction is CONTRACT because compaction/search visibility rules depend on it.
"""

from __future__ import annotations

from datetime import datetime, UTC
from enum import Enum


class RowVisibility(Enum):
    """Observable visibility state of a transcript row."""

    ACTIVE = "active"
    REWOUND = "rewound"
    COMPACTION_ARCHIVED = "compaction_archived"


def ensure_utc(value: datetime) -> datetime:
    """Return ``value`` normalized to UTC; reject naive datetimes."""
    if value.tzinfo is None or value.tzinfo.utcoffset(value) is None:
        raise ValueError("persistence timestamps must be timezone-aware; got a naive datetime")
    return value.astimezone(UTC)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
