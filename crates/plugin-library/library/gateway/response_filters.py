# Copied from Hermes Agent v1.0.8, file gateway/response_filters.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Gateway response filtering helpers.

These decide whether a completed agent turn should be delivered to the chat,
not what should be persisted in conversation history.
"""

from __future__ import annotations

import re
import unicodedata
from typing import Any

# Exact whole-response markers meaning "the agent intentionally chose not to
# reply". Keep small and explicit; arbitrary empty output remains an
# error/empty-response path, not silence. A lane that does not think in English
# translates the sentinel rather than dropping it, and the whole control token
# then reaches the user as content, so the translated forms are carried here
# too. zh-Hans is the only non-English locale this project ships documentation
# for, which is where the list stops.
LIVE_GATEWAY_SILENT_MARKERS = frozenset({
    "[SILENT]", "SILENT", "NO_REPLY", "NO REPLY",
    "[静默]", "静默", "[沉默]", "沉默",
    # Not a rendering of the sentinel word: a cron lane drifted to this label
    # (``[审核]``, "reviewed/audited") as its whole response and the token reached
    # the user's chat as content. A lone bracketed label IS the sentinel's shape,
    # so the observed drift is carried too — same whole-response rule as above.
    "[审核]", "审核",
})
# Longer than any marker could plausibly be, even with stray punctuation.
_MARKER_LENGTH_CAP = 64


def _strip_format_characters(text: str) -> str:
    """Drop Unicode *format* characters (category ``Cf``): zero-width space/joiners,
    BOM, bidi marks, soft hyphen.

    ``str.split()`` only breaks on whitespace, and ``Cf`` is not whitespace
    (``"\\u200b".isspace()`` is False), so an invisible character a model pastes
    into the sentinel survived canonicalization: ``[\\u200bSILENT]`` stopped
    matching and the whole control token was delivered to the chat as content.
    Only ``Cf`` is dropped — a whitespace or punctuation character still fails the
    match, and a response left empty by this is the empty-response path, not silence.
    """
    return "".join(ch for ch in text if unicodedata.category(ch) != "Cf")


def _strip_bracket_padding(text: str) -> str:
    """Drop whitespace hugging the *inside* of square brackets: ``[ SILENT ]`` -> ``[SILENT]``.

    Collapsing runs of whitespace (below) keeps the single space a model writes between the
    bracket and the token, so ``[ SILENT ]``, ``[SILENT ]`` and ``[ SILENT]`` canonicalized to
    themselves, matched no marker, and the whole control token was delivered as content
    (job 8bf097dcd9d2, 2026-10-10, hex ``5b2053494c454e54205d``). Padding is a rendering
    artifact of the token, not prose, so it goes — but only the whitespace directly inside the
    brackets: the space between a marker and the note after it (``[SILENT] nothing new``) and
    any bracketed word that is not a marker are untouched, so prose stays prose.
    """
    return re.sub(r"\s+\]", "]", re.sub(r"\[\s+", "[", text))


def _canonical_silence_candidate(text: str) -> str:
    return _strip_bracket_padding(" ".join(_strip_format_characters(text).strip().upper().split()))


def _is_edge_punctuation(ch: str) -> bool:
    # Square brackets stay structural so malformed ``[SILENT`` cannot become ``SILENT``.
    return ch not in "[]" and unicodedata.category(ch).startswith("P")


def _strip_edge_silence_punctuation(text: str) -> str:
    """Strip stray edge punctuation (``.NO_REPLY``, ``*NO_REPLY*``) without erasing marker structure."""
    start, end = 0, len(text)
    while start < end and _is_edge_punctuation(text[start]):
        start += 1
    while end > start and _is_edge_punctuation(text[end - 1]):
        end -= 1
    return text[start:end].strip()


def _canonical_silence_candidates(text: Any) -> tuple[str, ...]:
    """Canonical forms of a short marker-sized response; ``()`` when not a candidate at all."""
    stripped = text.strip() if isinstance(text, str) else ""
    if not 0 < len(stripped) <= _MARKER_LENGTH_CAP:
        return ()
    depunctuated = _strip_edge_silence_punctuation(stripped)
    forms = (stripped,) if depunctuated == stripped else (stripped, depunctuated)
    return tuple(_canonical_silence_candidate(f) for f in forms)


def is_intentional_silence_response(response: Any) -> bool:
    """True only when ``response`` is exactly a silence marker.

    Prose that merely mentions ``NO_REPLY`` must be delivered normally. A blank
    response is not silence either — that is the empty-response failure path.
    """
    return any(c in LIVE_GATEWAY_SILENT_MARKERS for c in _canonical_silence_candidates(response))


def _split_trailing_line(text: str) -> tuple[str, str]:
    """``(head, last line)`` of ``text`` with trailing blank space ignored; head is ``""`` when
    there is only one line."""
    head, _, tail = text.rstrip().rpartition("\n")
    return head.rstrip(), tail


def strip_trailing_silence_marker(response: Any) -> Any:
    """Drop a silence marker that closes a real reply on its own line.

    ``"Here is the answer.\\n\\nNO_REPLY"`` delivers ``"Here is the answer."``: the model
    answered, then also said it has nothing more to add, and the token is not meant for the
    reader. A bare marker is returned unchanged (that is the silence verdict, decided by
    :func:`is_intentional_silence_response`), and a marker inside a line is prose.
    """
    if not isinstance(response, str):
        return response
    head, tail = _split_trailing_line(response)
    return head if head.strip() and is_intentional_silence_response(tail) else response

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
