# Copied from Hermes Agent v1.0.8, file session_rules/replay_blocks.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Edit native provider replay blocks without reordering thinking or tool calls."""

from __future__ import annotations

from typing import Any

# Ordered provider replay sidecars the native converters send INSTEAD of ``content``:
# key -> (is a text block, build a text block, is a tool block).
ORDERED_REPLAY_SIDECARS = {
    "anthropic_content_blocks": (
        lambda b: b.get("type") == "text", lambda text: {"type": "text", "text": text},
        lambda b: b.get("type") == "tool_use",
    ),
    "bedrock_content_blocks": (
        lambda b: "text" in b, lambda text: {"text": text}, lambda b: "toolUse" in b,
    ),
}


def resync_ordered_sidecar(blocks: list[Any], text: str, spec: tuple) -> list[Any]:
    """*blocks* with every text block replaced by one block of *text*, at the first text block's
    slot (else before the first tool block). Thinking and tool blocks keep their order, so signed
    interleaved thinking still replays exactly."""
    is_text, make_text, is_tool = spec
    kept, slot = [], None
    for block in blocks:
        if isinstance(block, dict) and is_text(block):
            slot = len(kept) if slot is None else slot
            continue
        kept.append(block)
    if slot is None:
        slot = next((i for i, b in enumerate(kept) if isinstance(b, dict) and is_tool(b)), len(kept))
    if text:
        kept.insert(slot, make_text(text))
    return kept

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
