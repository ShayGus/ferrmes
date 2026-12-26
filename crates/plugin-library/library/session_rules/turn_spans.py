# Copied from Hermes Agent v1.0.8, file session_rules/turn_spans.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The constituent layout of a consecutive-user merge survivor (``MERGED_TURN_SPANS``): which text is whose, by uid,
so the persist override replaces exactly the current turn's own text. Standard library and ``session_rules.turns``.
"""

from __future__ import annotations

from typing import Any, Mapping, Optional
from session_rules.turns import (
    ABSORBED_MESSAGE_UIDS,
    MERGED_TURN_PREFIX,
    MERGED_TURN_SPANS,
    message_uid_or_none,
    uid_list,
)


def _span_texts(message: Mapping[str, Any], content: Any) -> Optional[list[str]]:
    spans, texts, pos = message.get(MERGED_TURN_SPANS), [], 0
    if not (isinstance(content, str) and isinstance(spans, list) and spans):
        return None
    for i, span in enumerate(spans):
        if not (isinstance(span, list) and len(span) == 2 and (span[0] is None or isinstance(span[0], str))
                and type(span[1]) is int and span[1] >= 0) or (i and content[pos:pos + 2] != "\n\n"):
            return None
        pos += 2 if i else 0
        texts.append(content[pos:pos + span[1]])
        pos += span[1]
    return texts if pos == len(content) else None


def constituents(message: Mapping[str, Any], content: str) -> list[list]:
    """``message``'s layout before a merge: its recorded spans, else one span. A composite without spans (restored,
    or copied by compaction) is ONE unattributed span: its uids sit at unknown offsets, the turn merged after it not."""
    if _span_texts(message, content) is not None:
        return [list(span) for span in message[MERGED_TURN_SPANS]]
    opaque = uid_list(message.get(ABSORBED_MESSAGE_UIDS)) or MERGED_TURN_PREFIX in message
    return [[None if opaque else message_uid_or_none(message), len(content)]]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
