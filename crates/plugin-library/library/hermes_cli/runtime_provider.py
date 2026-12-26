# Copied from Hermes Agent v1.0.8, file hermes_cli/runtime_provider.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared runtime provider resolution for CLI, gateway, cron, and helpers: the resolution ORDER
(:func:`resolve_runtime_provider`), api_mode / base_url helpers and the pool / OAuth / explicit paths.
Custom-provider lookup lives in :mod:`hermes_cli.runtime_provider_custom`; Azure Foundry,
OpenRouter/bare-custom, Bedrock and external-process builders in
:mod:`hermes_cli.runtime_provider_backends` — both re-exported here so
``hermes_cli.runtime_provider.<name>`` imports and test patches keep working."""

from __future__ import annotations

from typing import Optional
from hermes_cli.providers import is_official_openai_host
from utils import base_url_hostname, base_url_path

# Hosts that only speak one wire protocol. Mirrors host_mandated_api_mode in hermes_cli/providers.py
# so the runtime resolver stays in lockstep: api.meta.ai — prompt caching only on Responses;
# api.router.com — /v1/chat/completions is a minimal shim; api.anthropic.com — native Messages.
_HOST_MANDATED_API_MODES = {
    "api.x.ai": "codex_responses", "cli-chat-proxy.grok.com": "codex_responses", "api.meta.ai": "codex_responses",
    "api.actual.inc": "chat_completions", "api.router.com": "codex_responses", "api.anthropic.com": "anthropic_messages",
}


def _detect_api_mode_for_url(base_url: str) -> Optional[str]:
    """Auto-detect api_mode from the resolved base URL, or None. Exact-hostname matches reject
    lookalike subdomains (api.anthropic.com.attacker.test) and path-segment spoofing
    (proxy.test/api.anthropic.com/v1). Official OpenAI hosts (incl. us./eu. data-residency hosts)
    need Responses for GPT-5.x tool calls with reasoning.

    - Direct api.anthropic.com endpoints must use the native Messages API (``/v1/messages``). Anthropic also
    exposes an OpenAI-compat ``/chat/completions`` shim on the same host, but Pro/Max OAuth subscriptions
    are only billed against the native Messages route; hitting the shim accounts against a separate "extra
    usage" pool that is empty by default and surfaces as HTTP 400 "You're out of extra usage."  See issue
    #32243. - Third-party Anthropic-compatible gateways (MiniMax, Zhipu GLM, LiteLLM proxies, etc.)
    conventionally expose the native Anthropic protocol under a ``/anthropic`` suffix — treat those as
    ``anthropic_messages`` transport instead of the default ``chat_completions``. - Kimi Code's
    ``api.kimi.com/coding`` endpoint also speaks the Anthropic Messages protocol (the /coding route accepts
    Claude Code's native request shape).
    """
    normalized = (base_url or "").strip().lower().rstrip("/")
    hostname = base_url_hostname(base_url)
    mandated = _HOST_MANDATED_API_MODES.get(hostname) or ("codex_responses" if is_official_openai_host(base_url) else None)
    if mandated:
        return mandated
    path = base_url_path(normalized)
    if path.endswith(("/anthropic", "/anthropic/v1")) or (hostname == "api.kimi.com" and "/coding" in normalized):
        # Direct native Anthropic host: realign with providers.determine_api_mode, which already maps this
        # host to anthropic_messages. The exact-hostname match rejects lookalike subdomains
        # (api.anthropic.com.attacker.test) and path-segment spoofing (proxy.test/api.anthropic.com/v1).
        # (#32243)
        return "anthropic_messages"
    return None


def _anthropic_base_url_override_ok(base_url: str) -> bool:
    """Whether a configured ``model.base_url`` plausibly speaks the Anthropic Messages protocol:
    official Anthropic/Claude hosts, Azure Foundry, or ``/anthropic`` / Kimi ``/coding`` proxies
    (the same signal :func:`_detect_api_mode_for_url` uses). Otherwise the caller falls back to
    ``https://api.anthropic.com`` so a stale non-Anthropic URL cannot hijack native Anthropic."""
    candidate = (base_url or "").strip()
    hostname = (base_url_hostname(candidate) or "").lower() if candidate else ""
    return bool(hostname) and (hostname == "api.anthropic.com" or hostname.endswith((".anthropic.com", ".claude.com", ".azure.com"))
                               or _detect_api_mode_for_url(candidate) == "anthropic_messages")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
