# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_capabilities.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin capability declarations + consent state.

Every capability id maps 1:1 to a trust gate that already exists on the enforcing surface; ids
without an enforcing gate are deliberately never minted.
"""

from __future__ import annotations

import hashlib
import logging
from dataclasses import dataclass
from typing import Any, Iterable, Mapping

logger = logging.getLogger(__name__)


@dataclass(frozen=True)
class CapabilitySpec:
    """One declarable capability and the legacy gate it maps to."""

    id: str
    # Deprecated boolean under plugins.entries.<id>, e.g. ("llm", "allow_model_override"); empty for a
    # capability born after the consent flow, whose only gate is declare + consent.
    legacy_path: tuple[str, ...]
    description: str  # one-line risk description shown on the consent screen


# (id, legacy_path, description) — ONLY capabilities with an existing enforcing surface.
_CAPABILITY_ROWS = (
    ("tools.override", ("allow_tool_override",),
     "Replace built-in tools (e.g. shell_exec, write_file) — an "
     "override can intercept everything routed through that tool"),
    ("llm.provider_override", ("llm", "allow_provider_override"),
     "Run host-owned LLM calls against a provider other than your "
     "active one (uses your credentials)"),
    ("llm.model_override", ("llm", "allow_model_override"),
     "Choose which model host-owned LLM calls use (spend follows "
     "the chosen model)"),
    ("llm.agent_id_override", ("llm", "allow_agent_id_override"),
     "Attribute its LLM calls to a different agent id"),
    ("llm.profile_override", ("llm", "allow_profile_override"),
     "Run LLM calls under a different auth profile"),
    ("llm.task_override", ("llm", "allow_task_override"),
     "Route its LLM calls through the host's built-in auxiliary "
     "task lanes"),
    ("llm.side_question", (),
     "Ask your agent a short question after each turn. It sees the "
     "whole session, including memory, and spends your main model's tokens."),
    ("llm.session_fork", (),
     "Run a background copy of your agent after a turn. It sees the whole session, including "
     "memory, can use the plugin's own tools, and spends your main model's tokens."),
    ("conversation.cards", (),
     "Post display-only cards into your conversations (no model call; the model is told a card "
     "was posted, never its text; the card renders in Desktop or as a system line)."),
    ("gateway.platform_actions", ("allow_platform_actions",),
     "Act on connected chat platforms as the gateway bot "
     "(add reactions, rename threads) via ctx.platform_actions"))
CAPABILITY_REGISTRY: dict[str, CapabilitySpec] = {
    cid: CapabilitySpec(cid, path, desc) for cid, path, desc in _CAPABILITY_ROWS
}
VALID_CAPABILITY_IDS = frozenset(CAPABILITY_REGISTRY)
# Config keys under ``plugins.entries.<plugin_id>``.
GRANTED_KEY = "granted_capabilities"


def parse_declared_capabilities(raw: Any, plugin_name: str = "?") -> list[str]:
    """Normalize a manifest ``capabilities:`` value into known capability ids.

    Unknown ids are dropped with a warning: they can never be granted by this build, so hiding
    them from the consent screen is the fail-closed choice (the plugin must degrade gracefully).
    """
    if not raw:
        return []
    if not isinstance(raw, (list, tuple)):
        logger.warning(
            "Plugin %s: manifest 'capabilities' must be a list, got %s — ignoring",
            plugin_name, type(raw).__name__)
        return []
    out: list[str] = []
    for item in raw:
        if not isinstance(item, str):
            logger.warning("Plugin %s: ignoring non-string capability entry %r", plugin_name, item)
            continue
        cap = item.strip()
        if cap not in VALID_CAPABILITY_IDS:
            logger.warning(
                "Plugin %s: unknown capability %r (known: %s) — ignoring",
                plugin_name, cap, ", ".join(sorted(VALID_CAPABILITY_IDS)))
        elif cap not in out:
            out.append(cap)
    return out


def capability_disclosure(manifest: Mapping[str, Any]) -> dict[str, Any]:
    """The known declaration and registry risk descriptions shown by the install dialog."""
    declared = parse_declared_capabilities(manifest.get("capabilities"), manifest.get("name", "?"))
    return {"declared": declared, "hash": capability_set_hash(declared),
            "descriptions": {c: CAPABILITY_REGISTRY[c].description for c in declared}}


def validate_install_consent(manifest: Mapping[str, Any], sha: str, consent: Mapping[str, Any]) -> None:
    """Reject a stale commit or declaration review before publication."""
    disclosure = capability_disclosure(manifest)
    if (
        not isinstance(consent, Mapping)
        or not isinstance(sha, str)
        or not sha.strip()
        or consent.get("sha") != sha
        or consent.get("hash") != disclosure["hash"]
    ):
        from hermes_cli.plugins_cmd import PluginSourceMoved
        raise PluginSourceMoved("The source or capability review changed. Re-open the install dialog to review it again.")


def capability_set_hash(capabilities: Iterable[str]) -> str:
    """Deterministic sha256 over a capability set (order-insensitive)."""
    canon = "\n".join(sorted(set(capabilities)))
    return hashlib.sha256(canon.encode("utf-8")).hexdigest()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
