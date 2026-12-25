# Copied from Hermes Agent v1.0.8, file agent/plugin_llm.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin LLM facade — host-owned LLM access for trusted plugins (``ctx.llm``).

``complete`` / ``complete_structured`` (text + image inputs, JSON schema validation)
and their async siblings. Provider/model/agent_id/profile are explicit keyword
arguments mirroring the host config shape; the host owns routing, auth, timeouts
and fallback, so the plugin never sees raw tokens or keys. Every override knob is
gated by the per-plugin ``plugins.entries.<id>.llm.allow_*_override`` trust flags
(fail-closed: a missing block means "no overrides"). Backed by
:func:`agent.auxiliary_client.call_llm`.
"""

from __future__ import annotations

import json
import logging
import re
from dataclasses import dataclass, field
from typing import Any, Optional

logger = logging.getLogger(__name__)


@dataclass
class PluginLlmTextInput:
    """Text block in a structured input list."""

    text: str
    type: str = "text"


@dataclass
class PluginLlmImageInput:
    """Image block: ``data`` (raw bytes) or ``url`` (http(s)/data: URL).
    ``mime_type`` is required for non-PNG bytes to render across providers."""

    data: Optional[bytes] = None
    url: Optional[str] = None
    mime_type: str = "image/png"
    file_name: str = ""
    type: str = "image"


PluginLlmInput = PluginLlmTextInput | PluginLlmImageInput | dict[str, Any]


@dataclass
class PluginLlmUsage:
    """Token + cost usage; every field optional. ``cost_usd`` is the host's best estimate."""

    input_tokens: int = 0
    output_tokens: int = 0
    total_tokens: int = 0
    cache_read_tokens: int = 0
    cache_write_tokens: int = 0
    cost_usd: Optional[float] = None


@dataclass
class PluginLlmCompleteResult:
    """Result of :meth:`PluginLlm.complete`."""

    text: str
    provider: str
    model: str
    agent_id: str
    usage: PluginLlmUsage = field(default_factory=PluginLlmUsage)
    audit: dict[str, Any] = field(default_factory=dict)


@dataclass
class PluginLlmStructuredResult:
    """Result of :meth:`PluginLlm.complete_structured`.

    ``parsed`` is set only when JSON output was requested AND the response was
    valid JSON; ``content_type`` is then ``"json"``, otherwise ``"text"``."""

    text: str
    provider: str
    model: str
    agent_id: str
    usage: PluginLlmUsage = field(default_factory=PluginLlmUsage)
    parsed: Optional[Any] = None
    content_type: str = "text"
    audit: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class _TrustPolicy:
    """Resolved trust gate for one plugin's LLM access."""

    plugin_id: str
    allow_provider_override: bool = False
    allowed_providers: Optional[frozenset] = None  # None = no allowlist
    allow_any_provider: bool = False  # True when allowed_providers == ["*"]
    allow_model_override: bool = False
    allowed_models: Optional[frozenset] = None  # None = no allowlist
    allow_any_model: bool = False  # True when allowed_models == ["*"]
    allow_agent_id_override: bool = False
    allow_profile_override: bool = False
    # Lets ``complete(task=...)`` borrow the host's *built-in* aux task slots.
    # Slots the plugin registered itself are always allowed. Fail-closed.
    allow_task_override: bool = False


class PluginLlmTrustError(PermissionError):
    """Raised when a plugin attempts an LLM override without trust."""


_FENCE_RE = re.compile(r"```(?:json)?\s*(.+?)```", re.DOTALL | re.IGNORECASE)


def _strip_code_fences(text: str) -> str:
    """The first fenced code block's body, or the stripped text when unfenced."""
    match = _FENCE_RE.search(text)
    return match.group(1).strip() if match else text.strip()


def _parse_structured_text(*, text: str, json_mode: bool, json_schema: Optional[Any]) -> tuple[Optional[Any], str]:
    """``(parsed, content_type)``: ``"json"`` when parsing (and schema validation, if
    given) succeeded, ``"text"`` otherwise. Schema violations raise ``ValueError``;
    a missing ``jsonschema`` package skips validation with a debug log."""
    if not (json_mode or json_schema is not None) or not text:
        return None, "text"
    # The released order: the first fenced block (else the stripped reply) is the answer when it
    # parses. Only when it does not parse or fit the schema is the whole reply tried, for a JSON
    # value whose strings hold ``` fences; that fallback never adds an error of its own.
    fenced, whole = _strip_code_fences(text), text.strip()
    parsed = _json_or_missing(fenced)
    if parsed is not _NOT_JSON:
        try:
            _check_schema(parsed, json_schema)
            return parsed, "json"
        except ValueError:
            if whole == fenced or (parsed := _whole_reply(whole, json_schema)) is _NOT_JSON:
                raise
            return parsed, "json"
    parsed = _whole_reply(whole, json_schema) if whole != fenced else _NOT_JSON
    return (None, "text") if parsed is _NOT_JSON else (parsed, "json")


_NOT_JSON = object()


def _json_or_missing(candidate: str) -> Any:
    try:
        return json.loads(candidate)
    except (json.JSONDecodeError, ValueError):
        return _NOT_JSON


def _check_schema(parsed: Any, json_schema: Optional[Any]) -> None:
    """ValueError when ``parsed`` does not match ``json_schema``; no-op without ``jsonschema``."""
    if json_schema is None:
        return
    try:
        import jsonschema  # type: ignore[import-untyped]
        jsonschema.validate(parsed, json_schema)
    except ImportError:
        logger.debug("jsonschema unavailable; skipping schema validation")
    except jsonschema.ValidationError as exc:  # type: ignore[attr-defined]
        raise ValueError(f"Plugin LLM structured output did not match schema: {exc.message}") from exc


def _whole_reply(whole: str, json_schema: Optional[Any]) -> Any:
    """The whole reply parsed and fitting the schema, else ``_NOT_JSON`` (never raises).

    A fallback only: any failure here (a reply or schema that exhausts the recursion limit, an
    invalid schema, a ``$ref`` that does not resolve) leaves the released outcome of the
    fenced-block path in place."""
    try:
        parsed = _json_or_missing(whole)
        if parsed is not _NOT_JSON:
            _check_schema(parsed, json_schema)
        return parsed
    except Exception:  # health: allow BLE001 -- the fallback never adds an error of its own
        return _NOT_JSON

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
