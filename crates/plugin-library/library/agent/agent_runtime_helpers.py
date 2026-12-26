# Copied from Hermes Agent v1.0.8, file agent/agent_runtime_helpers.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Assorted AIAgent runtime helpers (message repair/sanitization, credential recovery, primary
runtime restore, prompt-cache policy, client construction, model switching, tool invocation).
Each function takes the parent ``AIAgent`` as ``agent`` except the stateless message helpers.
``_ra()`` resolves ``run_agent`` lazily so tests patching ``run_agent.X`` keep intercepting.
"""

from __future__ import annotations

import re
import time
from typing import Any
from agent.think_scrubber import THINK_TAG_NAMES
from agent.credential_pool import _parse_absolute_timestamp
from agent.credential_pool_model_cooldowns import record_plan_window
from agent.provider_error_resets import (
    body_reset, metadata_header, set_reset_from_retry_after, set_reset_from_unified_headers, set_reset_from_vendor_headers,
)
from agent.retry_utils import reset_delay_from_message, reset_envelope, retry_error_source
from session_rules.turns import repair_message_sequence

_TOOL_CALL_TAG_NAMES = ("tool_call", "tool_calls", "tool_result", "function_call", "function_calls", "toolcall")
# Optional XML namespace prefix: some models serialize native tool calls as <ns:function_calls>.
_NS_PREFIX = r"(?:[\w.-]+:)?"
_REASONING_BLOCK_PATTERNS = tuple(
    re.compile(rf"<{name}>.*?</{name}>", re.DOTALL | re.IGNORECASE) for name in THINK_TAG_NAMES
)
_TOOL_CALL_BLOCK_PATTERNS = tuple(
    re.compile(rf"<{_NS_PREFIX}{name}\b[^>]*>.*?</{_NS_PREFIX}{name}>", re.DOTALL | re.IGNORECASE)
    for name in _TOOL_CALL_TAG_NAMES
)
# Named <function name=...> blocks; boundary- and name-gated (see _THINK_STRIP_PATTERNS note).
_NAMED_FUNCTION_BLOCK_PATTERN = re.compile(
    r'(?:(?<=^)|(?<=[\n\r.!?:]))[ \t]*'
    r'<function\b[^>]*\bname\s*=[^>]*>'
    r'(?:(?:(?!</function>).)*)</function>', re.DOTALL | re.IGNORECASE,
)
_UNTERMINATED_REASONING_BLOCK_PATTERN = re.compile(
    rf'(?:^|\n)[ \t]*<(?:{"|".join(THINK_TAG_NAMES)})\b[^>]*>.*$', re.DOTALL | re.IGNORECASE
)
_ORPHAN_REASONING_TAG_PATTERN = re.compile(
    rf'</?(?:{"|".join(THINK_TAG_NAMES)})>\s*', re.IGNORECASE
)
_STRAY_TOOL_CALL_CLOSER_PATTERN = re.compile(
    rf'</(?:{_NS_PREFIX}(?:{"|".join(_TOOL_CALL_TAG_NAMES)}|function))>\s*', re.IGNORECASE
)
# An unclosed tool call is unrecoverable (#101899), so drop its remaining block.
# Stray argument tags only identify fragment lines, not the rest of the text
# (#102303). Require a line-start tag (optionally glued to a bare tool name,
# process_manage<arg_key>) or a line-ending closer (wait</arg_value>) so inline
# prose mentions and subsequent prose survive.
_UNTERMINATED_TOOL_CALL_PATTERN = re.compile(
    rf'(?:^|\n)[ \t]*<{_NS_PREFIX}(?:{"|".join(_TOOL_CALL_TAG_NAMES)})\b[^>]*>.*$'
    r'|(?:^|\n)[ \t]*[\w.:-]*</?arg_(?:key|value)\b[^\n]*'
    r'|(?:^|\n)[^\n<]*</arg_(?:key|value)>[ \t\r]*(?=\n|$)',
    re.DOTALL | re.IGNORECASE,
)


def _flatten_content_text(content: Any) -> str:
    """Flatten list/dict content (e.g. Anthropic-via-OpenRouter block lists) to text: a raw list
    hitting ``re.sub`` raises TypeError and the loop retries forever. Thinking/reasoning blocks
    are dropped outright; their text key varies per provider."""
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "".join(
            part if isinstance(part, str) else part.get("text")
            for part in content
            if isinstance(part, str) or (
                isinstance(part, dict)
                and str(part.get("type") or "").strip().lower() not in {"thinking", "reasoning", "redacted_thinking"}
                and isinstance(part.get("text"), str) and part.get("text")
            )
        )
    if isinstance(content, dict):
        return str(content.get("text") or content.get("content") or "")
    return str(content)


# Order matters: closed pairs first (case-insensitive so mixed-case tags don't fall through to the
# unterminated pass and eat trailing content), then tool-call XML blocks, the boundary+name-gated
# <function> block, the unterminated reasoning block, stray orphan reasoning tags, and finally stray
# tool-call CLOSERS only (bare/unterminated <function> is kept: a truncated streaming tail may still
# be valuable, matching OpenClaw's asymmetry).
_THINK_STRIP_PATTERNS = (
    *_REASONING_BLOCK_PATTERNS, *_TOOL_CALL_BLOCK_PATTERNS, _NAMED_FUNCTION_BLOCK_PATTERN,
    _UNTERMINATED_REASONING_BLOCK_PATTERN, _ORPHAN_REASONING_TAG_PATTERN,
    _STRAY_TOOL_CALL_CLOSER_PATTERN, _UNTERMINATED_TOOL_CALL_PATTERN,
)


def strip_think_blocks(agent, content: str) -> str:
    """Remove reasoning/thinking blocks from content, returning only visible text: closed tag
    pairs, unterminated open tags at a block boundary (mirrors ``gateway/stream_consumer.py``),
    stray orphan tags (all case-insensitive variants), and standalone tool-call XML blocks some
    open models emit; ``<function>`` is boundary- and ``name=``-gated so prose mentions survive."""
    content = _flatten_content_text(content) if content else ""
    for pattern in _THINK_STRIP_PATTERNS if content else ():
        content = pattern.sub('', content)
    return content


def _merge_user_content(prev_content: Any, cur_content: Any) -> Any:
    """Merged content for two adjacent user messages (``_UNMERGEABLE`` for unknown shapes):
    string+string joins with a blank line; list sides append as separate blocks."""
    if isinstance(prev_content, str) and isinstance(cur_content, str):
        return prev_content + ("\n\n" if prev_content and cur_content else "") + cur_content
    if isinstance(prev_content, list) and isinstance(cur_content, list):
        return list(prev_content) + list(cur_content)
    if isinstance(prev_content, list) and isinstance(cur_content, str):
        return list(prev_content) + ([{"type": "text", "text": cur_content}] if cur_content else [])
    if isinstance(prev_content, str) and isinstance(cur_content, list):
        return ([{"type": "text", "text": prev_content}] if prev_content else []) + list(cur_content)
    return _UNMERGEABLE


_UNMERGEABLE = object()
# The cache_ttl tiers accepted by config; mirrored by agent_init's live-agent snapshot.
VALID_CACHE_TTLS = ("5m", "1h")


def cache_ttl_means_disabled(ttl: Any) -> bool:
    """True when a ``prompt_caching.cache_ttl`` value means caching off (single predicate shared
    by ``agent_init`` and the stub policy paths). Unknown values (``"2h"``, ints) are NOT a disable."""
    if ttl in VALID_CACHE_TTLS:
        return False
    return ttl is False or ttl is None or str(ttl).lower() in ("off", "false", "disabled", "no", "none")


def extract_api_error_context(error: Exception) -> dict[str, Any]:
    """Extract structured rate-limit details from provider errors."""
    context: dict[str, Any] = {}
    error = retry_error_source(error)
    body = reset_envelope(error, getattr(error, "body", None))
    payload = (body.get("error") if isinstance(body.get("error"), dict) else body) if isinstance(body, dict) else None
    if isinstance(payload, dict):
        reason = payload.get("code") or payload.get("type") or payload.get("error")
        if isinstance(reason, str) and reason.strip():
            context["reason"] = reason.strip()
        message = payload.get("message") or payload.get("error_description")
        if not message and isinstance(payload.get("error"), str):
            message = payload.get("error")
        if isinstance(message, str) and message.strip():
            context["message"] = message.strip()
        if (reset := body_reset(payload) or (body_reset(body) if body is not payload else None)) is not None:
            context["reset_at"] = reset[0]
        elif _parse_absolute_timestamp(openrouter_reset := metadata_header(payload, "x-ratelimit-reset")) is not None:
            context["reset_at"] = openrouter_reset
    headers = getattr(getattr(error, "response", None), "headers", None)
    for retry_after in (headers, *(s.get("retry_after") for s in (payload, body) if isinstance(s, dict))):  # header first
        set_reset_from_retry_after(context, retry_after)  # then a body retry_after, nested or beside the error object
    if headers:
        if "reset_at" not in context and (ratelimit_reset := headers.get("x-ratelimit-reset")):
            context["reset_at"] = ratelimit_reset
        record_plan_window(context, headers)
        if "reset_at" not in context:
            set_reset_from_vendor_headers(context, headers)
        # Always read unified account status, even if another header supplied the deadline.
        set_reset_from_unified_headers(context, headers)
    if "message" not in context and str(error).strip():
        context["message"] = str(error).strip()[:500]
    if "reset_at" not in context and isinstance(context.get("message") or "", str):
        if (delay := reset_delay_from_message(context.get("message") or "")) is not None:
            context["reset_at"] = time.time() + delay
    # Preserve the original timestamp for diagnostics only after all usable waits.
    if "reset_at" not in context and isinstance(payload, dict) and ("reset_at" in payload or "resets_at" in payload):
        if expired := body_reset(payload, keep_expired=True):
            context["reset_at"] = expired[0]
    return context

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
