# Copied from Hermes Agent v1.0.8, file tools/skill_usage.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skill usage telemetry + provenance for the Curator: a sidecar ``~/.hermes/skills/.usage.json`` keyed by
skill name (never frontmatter — keeps telemetry out of user-authored SKILL.md and off bundled/hub skills).
Counter bumps are best-effort (DEBUG-logged failures never break the tool call); writes are atomic under a
cross-process lock. Curator management is an explicit ``created_by: agent`` marker written by skill_manage —
never inferred from location. Lifecycle: active -> stale -> archived (moved to .archive/); ``pinned`` opts
out of auto transitions, orthogonal to state."""

from __future__ import annotations

import json
import logging
from datetime import datetime, UTC
from pathlib import Path
from typing import Any
from hermes_constants import get_hermes_home

logger = logging.getLogger(__name__)
STATE_ACTIVE, STATE_STALE, STATE_ARCHIVED = "active", "stale", "archived"


def _skills_dir() -> Path:
    return get_hermes_home() / "skills"


def _usage_file() -> Path:
    return _skills_dir() / ".usage.json"


def _now_iso() -> str:
    return datetime.now(UTC).isoformat()


def read_skill_name(skill_md: Path, fallback: str) -> str:
    """The frontmatter ``name:`` field of a SKILL.md (first 4000 chars), else *fallback*."""
    try:
        lines = [line.strip() for line in skill_md.read_text(encoding="utf-8-sig", errors="replace")[:4000].split("\n")]
    except OSError:
        return fallback
    if "---" not in lines:
        return fallback
    block = lines[lines.index("---") + 1:]  # frontmatter runs to the closing --- or (truncated) end of text
    block = block[:block.index("---")] if "---" in block else block
    values = (line.split(":", 1)[1].strip().strip("\"'") for line in block if line.startswith("name:"))
    return next((v for v in values if v), fallback)


# --- Sidecar I/O ---
def _empty_record() -> dict[str, Any]:
    return {"created_by": None, "use_count": 0, "view_count": 0, "last_used_at": None, "last_viewed_at": None,
            "patch_count": 0, "patch_generation": 0, "last_reused_patch_generation": 0, "last_patched_at": None,
            "created_at": _now_iso(), "state": STATE_ACTIVE, "pinned": False, "archived_at": None,
            # When the curator first anchored this skill's inactivity clock (seed or re-anchor); None = never seen.
            "first_seen_at": None}


def _backfilled(rec: Any) -> dict[str, Any]:
    """*rec* with every missing default key appended (a fresh record when not a dict)."""
    if not isinstance(rec, dict):
        return _empty_record()
    return {**rec, **{k: v for k, v in _empty_record().items() if k not in rec}}


def _load_usage_strict() -> dict[str, dict[str, Any]]:
    """The map, raising on an UNREADABLE sidecar (a missing file is still {}); non-dict values dropped.
    A top-level value that is not an object is damage too, not "no records"."""
    path = _usage_file()
    data = json.loads(path.read_text(encoding="utf-8-sig")) if path.exists() else {}
    if not isinstance(data, dict):
        raise ValueError(f"{path} holds a JSON {type(data).__name__}, not an object")
    return {str(k): v for k, v in data.items() if isinstance(v, dict)}


def load_usage() -> dict[str, dict[str, Any]]:
    """The whole .usage.json map (non-dict values dropped); {} on missing/corrupt."""
    try:
        return _load_usage_strict()
    except (OSError, ValueError) as e:  # json.JSONDecodeError subclasses ValueError
        logger.debug("Failed to read %s: %s", _usage_file(), e)
        return {}


def get_record(skill_name: str) -> dict[str, Any]:
    """The (backfilled) record for *skill_name*; fresh defaults if missing."""
    return _backfilled(load_usage().get(skill_name))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
