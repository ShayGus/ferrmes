# Copied from Hermes Agent v1.0.8, file agent/conversation_compression_scaffolding.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Which user-role rows are runtime scaffolding rather than something the person typed.

Also the todo-snapshot block compaction folds into the trailing user row: it runs from
``TODO_INJECTION_HEADER`` to a line holding only ``TODO_INJECTION_FOOTER``. The footer lets a strip keep
user text that came after the block: the pre-call repair (``_merge_consecutive_users``) can join the next
user turn onto a row that already carries a snapshot, and todo content may itself hold blank lines, so
nothing else marks where the block ends (#137652).
"""

from __future__ import annotations

from typing import Any
from session_rules.turns import HOOK_WAKE_PREFIX


def _message_text(message: Any) -> str:
    content = message.get("content") if isinstance(message, dict) else None
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(
            str(part.get("text") or part.get("content") or "") for part in content if isinstance(part, dict)
        )
    return ""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
