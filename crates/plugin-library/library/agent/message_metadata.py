# Copied from Hermes Agent v1.0.8, file agent/message_metadata.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Internal metadata attached to durable conversation messages."""

from __future__ import annotations

from typing import Any, Mapping
from session_rules.turns import MESSAGE_UID, WITHHELD_PROMPT, withheld_prompt_text

# Connector data-use requirement on a tool message; persisted inside ``display_metadata``, never sent to a model.
DATA_USE = "data_use"


def data_use_requirement(messages: Any) -> frozenset[str]:
    """The union of ``data_use`` over *messages*: what the model receiving them must guarantee."""
    return frozenset(r for m in messages or () if isinstance(m, Mapping) for r in m.get(DATA_USE) or ())


def without_withheld_prompts(messages: Any) -> Any:
    """*messages* with the vetoed text dropped from each row's ``display_metadata`` (copies only where
    one is present), for hand-offs that leave the host with whole row dicts (memory providers)."""
    if not isinstance(messages, list) or not any(withheld_prompt_text(m) is not None for m in messages):
        return messages
    return [
        {**m, "display_metadata": {k: v for k, v in m["display_metadata"].items() if k != WITHHELD_PROMPT}}
        if withheld_prompt_text(m) is not None else m
        for m in messages
    ]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
