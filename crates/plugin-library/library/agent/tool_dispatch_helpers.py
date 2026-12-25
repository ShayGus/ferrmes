# Copied from Hermes Agent v1.0.8, file agent/tool_dispatch_helpers.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Tool-dispatch helpers — parallelism gating, multimodal envelopes, mutation tracking.

Stateless utilities extracted from ``run_agent.py`` (which re-exports each name): the
batch-parallelism planner (path-overlap admission; V4A patch scope comes from patch-body
headers, not a decoy ``path=``), multimodal ``{"_multimodal": True, "content": [...],
"text_summary": ...}`` envelope helpers, file-mutation verifier inputs, trajectory
normalisation, and the tool-result message constructor with untrusted-content wrapping. Moved
from ``tool_executor`` (not re-exported): the blocked-call result (emits its terminal
post_tool_call) and the pruned-argument refusal.
Beside the blocked-call result: the per-call claim that keeps its post_tool_call single when a
sequential worker blocks a call its runner already gave up on.
"""

from __future__ import annotations

from typing import Optional

# Tools whose results carry attacker-controllable content; outputs under 32 chars skip wrapping.
_UNTRUSTED_TOOL_NAMES = frozenset({"web_extract", "web_search"})
_UNTRUSTED_TOOL_PREFIXES = ("browser_", "mcp_")


def _is_untrusted_tool(name: Optional[str]) -> bool:
    return bool(name) and (name in _UNTRUSTED_TOOL_NAMES or name.startswith(_UNTRUSTED_TOOL_PREFIXES))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
