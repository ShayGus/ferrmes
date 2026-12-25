# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_events.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Public event bridge for plugin backends (``plugin_api.py``, slash commands).

A plugin's backend runs inside the gateway process. To push an update to its
OWN desktop half it emits on the app's global event stream — the same stream
``host.onEvent`` subscribes to in the renderer::

    from hermes_cli.plugin_events import broadcast_plugin_event

    broadcast_plugin_event("rss-reader", "feed.updated", {"count": 3})
    # event "plugin.rss-reader.feed.updated" reaches every connected desktop client

The desktop half filters for its own name::

    host.onEvent('plugin.rss-reader.feed.updated', ({ payload }) => …)

This module is the sanctioned door for that: plugin backends must never import
``tui_gateway.server`` privates (``_broadcast_global_event``), whose signature
is core-internal. The ``plugin.`` prefix keeps plugin traffic out of core's own
event names (``skin.changed``, ``session.reclaimed``, …).

Delivery is per process: the frame goes to the clients of the gateway the
caller runs in. Under ``hermes serve`` (the Desktop backend, where plugin
routers, slash commands and the agent turn's tools/hooks run) that is every
connected window; a call from the ``dashboard.turn_isolation`` compute-host
child rides the host pipe to ``hermes serve`` and fans out there. A process
with no Desktop client at all (``hermes gateway run``, ``hermes chat``, cron)
has nobody to deliver to: the call is a logged no-op.
"""

from __future__ import annotations

import logging
import re
from dataclasses import dataclass
from typing import Literal

logger = logging.getLogger(__name__)
#: Every plugin event name starts with this — core owns all other names.
PLUGIN_EVENT_PREFIX = "plugin."
# Plugin ids are the catalog names (``plugin_catalog._NAME_RE``): lowercase, digits, ``_``/``-``.
# No dot: ``plugin.<id>.`` must be an unambiguous prefix, so an id can never spell a neighbour's
# namespace (``other.x`` would read as plugin ``other``).
_PLUGIN_ID_RE = re.compile(r"^[a-z0-9_-]{1,64}$")
# Dotted hierarchy like core's own names (``display.install.done``): non-empty segments of
# [A-Za-z0-9_-], so ``../x``, ``a..b``, a leading/trailing dot, slashes and whitespace are refused.
_EVENT_RE = re.compile(r"^[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$")


@dataclass(frozen=True, slots=True)
class SessionSummary:
    session_id: str
    title: str | None
    source: str
    message_count: int


@dataclass(frozen=True, slots=True)
class RegisteredTool:
    name: str
    toolset: str
    description: str


@dataclass(frozen=True, slots=True)
class RegisteredPlugin:
    key: str
    name: str
    version: str
    kind: str
    enabled: bool


@dataclass(frozen=True, slots=True)
class PluginInventory:
    """A point-in-time listing, not permission to invoke a tool."""

    plugins: tuple[RegisteredPlugin, ...]
    tools: tuple[RegisteredTool, ...]


@dataclass(frozen=True, slots=True)
class SubagentEvent:
    phase: Literal["start", "stop"]
    parent_session_id: str | None
    parent_turn_id: str
    child_session_id: str | None
    child_role: str | None
    status: str | None = None
    duration_ms: int | None = None


def plugin_event_name(plugin_id: str, event: str, *, kind: str = "event") -> str:
    """The wire name for one plugin event (or RPC method, ``kind``): ``plugin.<plugin_id>.<event>``.

    Raises ``ValueError`` for an id or event that cannot form one — a silently
    mangled name would strand the desktop half waiting on a name nobody emits.
    """
    if not isinstance(plugin_id, str) or not _PLUGIN_ID_RE.match(plugin_id):
        raise ValueError(f"invalid plugin id {plugin_id!r}: expected [a-z0-9_-]{{1,64}}")
    if not isinstance(event, str) or len(event) > 128 or not _EVENT_RE.match(event):
        raise ValueError(
            f"invalid plugin {kind} {event!r}: expected dot-separated segments of [A-Za-z0-9_-] "
            "(the plugin id already namespaces the name)"
        )
    return f"{PLUGIN_EVENT_PREFIX}{plugin_id}.{event}"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
