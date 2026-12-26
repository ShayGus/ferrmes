# Copied from Hermes Agent v1.0.8, file agent/history_commentary.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Display-only Codex commentary projection shared by REST and gateway history.

Provider items and the stored reasoning string remain untouched for model replay.
Only the projected fields may be used for public transcript text.
"""

import json


def _phase_message_items(message: dict, phases: frozenset[str | None]) -> list[str]:
    items = message.get("codex_message_items")
    if isinstance(items, str):
        try:
            items = json.loads(items)
        except (TypeError, ValueError):
            return []
    if not isinstance(items, list):
        return []
    result = []
    for item in items:
        if (
            not isinstance(item, dict)
            or item.get("type") != "message"
            or item.get("role") != "assistant"
        ):
            continue
        phase, content = item.get("phase"), item.get("content")
        if phase is not None and not isinstance(phase, str):
            continue
        normalized_phase = phase.strip().lower() if isinstance(phase, str) else None
        if normalized_phase not in phases or not isinstance(content, list):
            continue
        # Keep whitespace-only parts, as live delivery does: a newline can make the next tag a block.
        text = "".join(
            part["text"]
            for part in content
            if isinstance(part, dict)
            and part.get("type") == "output_text"
            and isinstance(part.get("text"), str)
        ).strip()
        if text:
            result.append(text)
    return result


def commentary_items(message: dict) -> list[str]:
    return _phase_message_items(message, frozenset({"commentary"}))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
