# Copied from Hermes Agent v1.0.8, file agent/transports/chat_completions.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""OpenAI Chat Completions transport (default api_mode for OpenAI-compatible providers).

Messages/tools are already OpenAI-shaped, so convert_* are near-identity; the
provider-specific work lives in build_kwargs (max_tokens, reasoning, extra_body).
"""

from typing import Any
from agent.reasoning_effort import (
    KIMI_K3_EFFORTS,
    KIMI_K3_OVERRIDES,
    clamp_effort,
    kimi_supported_efforts,
    requested_effort,
    tokenhub_effort,
)
from agent.message_metadata import DATA_USE, MESSAGE_UID, data_use_requirement
from session_rules.turns import coalesce_tool_call_id
from agent.moonshot_schema import is_moonshot_model, sanitize_moonshot_tools
from agent.transports.base import ProviderTransport
from agent.transports.types import NormalizedResponse, ToolCall, Usage

RESPONSES_TOOL_CALL_FIELDS = frozenset({"call_id", "response_item_id", "_codex_output_index"})
_ROUTER_TIMEOUT_SHIM = "Connect timeout, please try again later."


def _has_positive_completion_tokens(usage: Any) -> bool:
    """Return whether a response usage object proves text was generated."""
    for field in ("completion_tokens", "output_tokens"):
        value = usage.get(field) if isinstance(usage, dict) else getattr(usage, field, None)
        if isinstance(value, (int, float)) and not isinstance(value, bool) and value > 0:
            return True
    return False


def router_timeout_shim_may_follow(text: str) -> bool:
    """True while streamed text is still a prefix of the shim sentinel (hold it back until judged)."""
    return bool(text) and _ROUTER_TIMEOUT_SHIM.startswith(text.lstrip())


def is_router_timeout_shim(response: Any) -> bool:
    """Recognize a router failure encoded as a successful ChatCompletion (#68396).

    Some OpenAI-compatible routers answer an upstream connect timeout with HTTP 200 and the
    sentinel as the sole assistant message. Only the exact sentinel, with no tool calls and no
    positive ``completion_tokens``/``output_tokens`` proof of generation, is a shim — a model
    that really produced those words keeps its usage evidence. Shared by every consumer of an
    OpenAI-compatible response: ``validate_response``, the stream assembler, the
    iteration-limit summary and the auxiliary ``_validate_llm_response``.
    """
    choices = getattr(response, "choices", None)
    if not isinstance(choices, list) or len(choices) != 1:
        return False
    message = getattr(choices[0], "message", None)
    content = getattr(message, "content", None)
    if not isinstance(content, str) or content.strip() != _ROUTER_TIMEOUT_SHIM:
        return False
    if getattr(message, "tool_calls", None):
        return False
    return not _has_positive_completion_tokens(getattr(response, "usage", None))


from agent.gemini_model_family import effective_gemini_max_output_tokens
from agent.gemini_urls import is_native_gemini_base_url

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
