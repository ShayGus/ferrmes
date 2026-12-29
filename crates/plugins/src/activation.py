# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""What a plugin gives to a gateway that already runs, and what waits for the next session.

`ferrmes_library` has to be imported before.
"""

from collections.abc import Iterable

from ferrmes_library import MissingName
from ferrmes_plugin_manifests import missing_python_dependencies
from hermes_cli.plugins_ledger import PluginRegistration
from hermes_cli.plugins_manifest import PluginManifest

# The gateway asks these hooks for each message, so they work as soon as they are registered.
GATEWAY_TRANSFORM_HOOKS = frozenset({
    "transform_llm_output", "transform_tool_result", "transform_terminal_output", "pre_gateway_dispatch",
    "gateway_platform_event", "pre_command",
})


def activation_summaries(manager: PluginManager) -> list[dict]:
    """One summary for each plugin that runs. Hermes: hermes_cli/plugins_activation.py."""
    return [_summary(key, plugin.manifest, [one for one in manager.owned.get(key, ()) if one.active])
            for key, plugin in list(manager.plugins.items()) if plugin.runs]


def _summary(plugin_key: str, manifest: PluginManifest, registrations: list[PluginRegistration]) -> dict:
    """What the plugin registered: `activated_now` works at once, and `deferred` in the next session. A part without a
    name is not there.

    Hermes: plugin_activation_summary in hermes_cli/plugins_activation.py.
    """
    name = manifest.name or plugin_key
    kinds: dict[str, list[str]] = {}
    for one in registrations:
        kinds.setdefault(one.kind, []).append(str(one.key))
    hooks = set(kinds.get("hook", ()))
    now = _named(gateway_commands=kinds.get("command", ()), gateway_transforms=hooks & GATEWAY_TRANSFORM_HOOKS,
                 hooks=hooks - GATEWAY_TRANSFORM_HOOKS, locales=kinds.get("locale", ()))
    deferred = _named(tools={*kinds.get("tool", ()), *manifest.provides_tools},
                      prompt=kinds.get("system_prompt_section", ()), mcp_servers=set(kinds.get("portable_mcp", ())))
    summary = {"name": name, "key": plugin_key, "activated_now": now, "deferred": deferred}
    if manifest.kind == "model-provider":
        # Hermes asks the part that loads the providers. Without that part, no provider of a plugin works.
        summary["load_error"] = str(MissingName("providers.plugin_load_error"))
    if missing := missing_python_dependencies(manifest):
        summary["missing_dependencies"] = missing
    return summary


def _named(**parts: Iterable[str]) -> dict[str, list[str]]:
    return {part: sorted(names) for part, names in parts.items() if names}


def dependency_blocked_summaries(manager: PluginManager) -> list[dict]:
    """The plugins with an error that need a Python package which this process cannot import. It can be there since the
    start, so a restart can help.

    Hermes: hermes_cli/plugins_activation.py.
    """
    return [{"name": plugin.manifest.name or key, "key": key, "activated_now": {}, "deferred": {},
             "missing_dependencies": missing}
            for key, plugin in list(manager.plugins.items())
            if plugin.error and (missing := missing_python_dependencies(plugin.manifest))]
