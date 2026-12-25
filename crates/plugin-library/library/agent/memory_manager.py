# Copied from Hermes Agent v1.0.8, file agent/memory_manager.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""MemoryManager — fans the agent's memory hooks out to registered providers.

The builtin provider is always allowed; only ONE external plugin provider may be
registered at a time (tool-schema bloat, conflicting backends).
"""

from __future__ import annotations

import logging
from agent.memory_caller_scope import bound_scope, refused_tool_message
from agent.memory_context import StreamingContextScrubber, build_memory_context_block, provider_visible_messages
from session_rules.turns import sanitize_context
from agent.memory_manager_tools import normalize_tool_schema
from agent.memory_provider import MemoryProvider, PRE_COMPRESS_CHECKPOINT_API_VERSION, SessionMemory, ctx_bound, spawn_context_thread
from hermes_constants import hermes_home_key
from tools.registry import tool_error

logger = logging.getLogger(__name__)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
