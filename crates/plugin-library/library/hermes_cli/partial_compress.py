# Copied from Hermes Agent v1.0.8, file hermes_cli/partial_compress.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Boundary-aware partial compression — "summarize up to here".

* **Role alternation.** The compressed head ends with summary/handoff content (assistant- or user-
role, possibly a trailing todo snapshot). The verbatim tail must begin with a ``user`` message so
the rejoined history keeps the user↔assistant alternation that providers validate.
* **No silent context mutation.** Manual, user-invoked; rotates the session exactly like
``/compress`` (via the caller), so the prompt-cache reset is explicit and expected.
"""

from __future__ import annotations

from typing import Optional

#: Recent exchanges preserved verbatim when ``/compress here`` has no explicit count.
DEFAULT_KEEP_LAST = 2
#: Hard ceiling so a fat-fingered ``/compress here 9999`` clamps instead of no-op'ing.
MAX_KEEP_LAST = 100


def parse_partial_compress_args(raw_args: str) -> tuple[bool, int, Optional[str]]:
    """Parse the argument string after ``/compress`` into ``(partial, keep_last, focus_topic)``.

    ``here [N]`` / ``up to here [N]`` / ``--keep N`` / ``-k N`` / ``--keep=N`` select the
    boundary-aware form; anything else is a focus topic for full ``/compress <focus>``.
    """
    text = (raw_args or "").strip()
    if not text:
        return False, DEFAULT_KEEP_LAST, None

    lowered = text.lower()
    if lowered.startswith("up to here"):
        lowered = lowered[len("up to ") :]
        text = text[len("up to ") :]

    tokens = lowered.split()
    head = tokens[0] if tokens else ""

    if head == "here":
        keep = _coerce_keep(tokens[1]) if len(tokens) >= 2 else DEFAULT_KEEP_LAST
        return True, keep, None
    if head in ("--keep", "-k") and len(tokens) >= 2:
        return True, _coerce_keep(tokens[1]), None
    if head.startswith("--keep="):
        return True, _coerce_keep(head.split("=", 1)[1]), None

    return False, DEFAULT_KEEP_LAST, text or None


def extract_compress_flags(raw_args: str) -> tuple[str, bool, bool]:
    """Strip ``--preview``/``--dry-run``/``--aggressive`` (anywhere in the string) and return
    ``(remaining_args, preview, aggressive_requested)``.

    ``preview`` means report what WOULD be compressed and change nothing. No surface implements an
    LLM-free hard-truncate path, so callers surface "not supported" for ``--aggressive`` instead of
    treating it as a focus topic.
    """
    preview = False
    aggressive = False
    kept: list[str] = []
    for tok in (raw_args or "").split():
        low = tok.lower()
        if low in ("--preview", "--dry-run", "--dryrun"):
            preview = True
        elif low == "--aggressive":
            aggressive = True
        else:
            kept.append(tok)
    return " ".join(kept), preview, aggressive


def _coerce_keep(value: str) -> int:
    """Parse a keep-count token, clamping to [1, MAX_KEEP_LAST]."""
    try:
        n = int(value)
    except (TypeError, ValueError):
        return DEFAULT_KEEP_LAST
    return max(1, min(n, MAX_KEEP_LAST))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
