# Copied from Hermes Agent v1.0.8, file tools/skill_ledger.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-mutation skill audit ledger + single-edit rollback.

Every skill mutation (any actor) appends one JSONL entry to
``~/.hermes/skills/.curator_ledger.jsonl`` with before/after file manifests whose
contents are stored content-addressed (sha256-deduped) under
``~/.hermes/.curator_backups/blobs/``. JSONL, not the state DB: durable, greppable,
survives DB resets. TELEMETRY, NOT A GATE: every public write path swallows and
logs — except ``rollback_entry``, which FAILS CLOSED when its safety capture fails.
"""

from __future__ import annotations

from contextlib import suppress
import json
import logging
from pathlib import Path
from typing import Any, Optional
from hermes_constants import get_hermes_home

logger = logging.getLogger(__name__)


def _skills_dir() -> Path:
    return get_hermes_home() / "skills"


def ledger_path() -> Path:
    return _skills_dir() / ".curator_ledger.jsonl"


def _read_ledger(what: str, *, quiet_missing: bool = False) -> Optional[bytes]:
    """Raw ledger bytes, or ``None`` (after a warning) when the file cannot be read or is not UTF-8.
    ``quiet_missing`` keeps a merely absent ledger silent — normal for a fresh install."""
    try:
        raw = ledger_path().read_bytes()
        # Windows editors may prepend a UTF-8 BOM. Normalize it away so every
        # consumer can decode ordinary UTF-8 without treating the first row as malformed.
        return raw.decode("utf-8-sig").encode("utf-8")
    except (OSError, UnicodeError) as exc:
        if not (quiet_missing and isinstance(exc, FileNotFoundError)):
            logger.warning("skill_ledger: ledger unreadable (%s); %s", exc, what)
        return None


def list_entries(skill: Optional[str] = None, limit: Optional[int] = None) -> list[dict[str, Any]]:
    """Read the ledger, newest first. Malformed lines are skipped."""
    raw = _read_ledger("listing empty", quiet_missing=True)  # missing/unreadable/undecodable == empty
    if raw is None:
        return []
    rows: list[dict[str, Any]] = []
    for line in raw.decode("utf-8").splitlines():
        with suppress(json.JSONDecodeError):
            row = json.loads(line) if line.strip() else None
            if isinstance(row, dict) and (not skill or row.get("skill") == skill):
                rows.append(row)
    rows.reverse()
    return rows[:limit] if limit is not None and limit >= 0 else rows

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
