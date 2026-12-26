# Copied from Hermes Agent v1.0.8, file agent/prompt_cache_scope.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Rotation-stable logical cache scope for prompt_cache_key derivation.

Legacy compression rotation mints a new physical ``session_id`` mid-conversation, moving it
into a fresh cache bucket. ``resolve_prompt_cache_scope()`` maps the physical id to the ROOT
of its compression lineage — NOT ``get_conversation_root`` (the Portal-attribution walk),
which would collapse /branch children and delegate trees into one id. ``/new`` starts a
fresh scope; fork children (branch, delegate, tool-tagged) are isolated from their parent, and one
parent's delegated children share a scope of their own (``sibling_cache_scope``). Hosts minting one id
per RESPONSE declare the conversation via ``gateway_session_key``, which wins over the lineage
walk and is hashed to ``gwk_<sha256[:24]>`` (it embeds platform/chat/user identifiers).
"""

from typing import Any

_SIBLING_SCOPE_PREFIX = "sub_"


def is_sibling_cache_scope(scope: Any) -> bool:
    """True when *scope* is the one a parent's children share (:func:`sibling_cache_scope`)."""
    return isinstance(scope, str) and scope.startswith(_SIBLING_SCOPE_PREFIX)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
