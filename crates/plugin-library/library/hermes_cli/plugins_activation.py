# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_activation.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Mid-run plugin activation: what a just-loaded plugin does NOW vs next session (#87770).

One seam for every surface: ``PluginManager.on_plugin_loaded`` fires with one
:func:`plugin_activation_summary` per loaded plugin. Gateway handlers (slash commands, transform hooks,
platform callbacks) are live as soon as the plugin loads; portable MCP servers and skills go live in
the open chats of the plugin's profile (:func:`load_and_go_live`; MCP tools are deferred behind
tool_search, so the cached prompt prefix is unchanged); Python tools and system-prompt sections stay
deferred to the next session (prompt-cache invariant, same as ``/skills install``).
:func:`activate_plugin_now` is what the install / enable / update surfaces call after a successful
config or tree change.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugins_activation.py.
def _gateway_present():
    # A ferrmes gateway holds flock for its lifetime and does not install a service.
    import fcntl
    from pathlib import Path

    from hermes_constants import get_default_hermes_root, get_hermes_home

    for home in {Path(get_hermes_home()).resolve(), Path(get_default_hermes_root()).resolve()}:
        try:
            with (home / "gateway.lock").open("r+b") as handle:
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except (BlockingIOError, PermissionError):
            return True
        except FileNotFoundError:
            continue
    return False


# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def dependency_restart_hint(missing, processes):
    """What to do when a running program cannot import the packages of a plugin. Hermes names `hermes pm repair`."""
    from hermes_cli.plugins_activation import _RESTART_LINES
    from hermes_cli.plugins_loader import installed_in_selected_environment

    deps, restart = ", ".join(missing), "\n".join(_RESTART_LINES[process] for process in processes)
    if installed_in_selected_environment(missing):
        return (f"Its Python dependencies ({deps}) were installed after the running gateway or dashboard "
                "started, and a running process never switches dependency environments. Restart them to "
                f"load the plugin:\n{restart}")
    return (f"Its Python dependencies ({deps}) are not installed. Install the plugin again with "
            f"`ferrmes plugins install --force`, then restart:\n{restart}")
# ----------------------------------------------------------------------------------------------------

import logging
from pathlib import Path
from typing import Any, Optional

logger = logging.getLogger(__name__)


def find_activation(summaries: Optional[list[dict[str, Any]]], name: str) -> Optional[dict[str, Any]]:
    """The summary for ``name`` (manifest name, canonical key, or bare leaf of the key)."""
    for entry in summaries or ():
        key = str(entry.get("key") or "")
        if name in (entry.get("name"), key, key.rsplit("/", 1)[-1]):
            return entry
    return None


def reload_running_gateway() -> Optional[dict[str, Any]]:
    """Ask the gateway serving this profile (its own socket, else the multiplexer's for a served
    secondary) to force plugin re-discovery, so an enable loads and a disable unloads in the running
    gateway now. The ``reload-plugins`` answer, or None when no gateway answered."""
    try:
        from gateway.control_socket import reload_gateway_plugins
        from hermes_constants import get_default_hermes_root, get_hermes_home
        home = Path(get_hermes_home())
        answer = reload_gateway_plugins(home)
        if answer is None:
            root = Path(get_default_hermes_root())
            if root.resolve() != home.resolve():  # a served secondary: the multiplexer's socket
                answer = reload_gateway_plugins(root, profile_home=home)
        return answer
    except Exception:
        logger.debug("gateway reload-plugins nudge failed", exc_info=True)
        return None


_RESTART_LINES = {"gateway": "  hermes gateway restart",
                  "backend": "  quit and reopen the Hermes desktop app (or restart hermes dashboard)"}


def activation_hint(result: dict[str, Any]) -> str:
    """One honest sentence for CLI surfaces from an :func:`activate_plugin_now` result; empty when
    there is nothing to say."""
    act = result.get("activation") or {}
    live = act.get("live_now") or {}
    connected = [s for s in live.get("mcp_servers") or () if s.get("connected")]
    lines = []
    if connected or live.get("skills"):
        tools = sum(len(s.get("tools") or ()) for s in connected)
        lines.append(f"Live in open chats now: {tools} MCP tools, {len(live.get('skills') or ())} skills.")
    lines.extend(f"MCP server {s['name']} not connected: {s.get('error') or 'unknown error'}"
                 for s in live.get("mcp_servers") or () if not s.get("connected"))
    has_activation_details = bool(lines)
    if result.get("backend_error"):
        lines.insert(0, f"Dashboard / Desktop backend activation failed: {result['backend_error']}. "
                     "Restart that backend to load the plugin.")
    if missing := act.get("missing_dependencies"):
        return "\n".join([*lines, dependency_restart_hint(missing, act.get("missing_in") or [])])
    if failed := act.get("dashboard_api_failed"):
        lines.append(f"The updated dashboard API of {', '.join(failed)} failed to load; "
                     "the previous version keeps serving.")
    if error := act.get("load_error"):
        return "\n".join([*lines, f"The updated provider plugin failed to load ({error}); "
                                  "the previous version keeps serving."])
    if not result.get("gateway_reloaded"):
        # Live in open chats, or no gateway runs or is installed for this profile (first-time setup):
        # a messaging gateway that starts later loads it at boot, so a restart applies to nothing.
        if has_activation_details or not _gateway_present():
            return "\n".join(lines)
        return "\n".join([*lines, "Restart the gateway for the plugin to take effect:\n  hermes gateway restart"])
    now, deferred = act.get("activated_now") or {}, act.get("deferred") or {}
    parts = []
    if now:
        now_labels = {"provider": "model provider (new sessions use this version)"}
        parts.append("active in the running gateway now: " + ", ".join(now_labels.get(k, k) for k in sorted(now)))
    if deferred:
        labels: dict[str, str] = {"tools": "tools (next session)", "prompt": "system prompt (next session)",
                                  "mcp_servers": "MCP servers (next session)"}
        parts.append("deferred: " + ", ".join(labels.get(k, k) for k in sorted(deferred)))
    if restarted := result.get("platforms_restarted"):
        parts.append("platform adapters restarted on the new version: " + ", ".join(restarted))
    if not parts:
        if result.get("backend_error"):
            return "\n".join([*lines, "Gateway reloaded plugins."])
        return "\n".join([*lines, "Gateway reloaded plugins; nothing of this plugin needs a session or restart."])
    return "\n".join([*lines, "Gateway reloaded plugins — " + "; ".join(parts) + "."])

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
