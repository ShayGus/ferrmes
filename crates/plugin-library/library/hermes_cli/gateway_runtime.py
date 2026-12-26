# Copied from Hermes Agent v1.0.8, file hermes_cli/gateway_runtime.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Validated, credential-free gateway endpoint discovery for local clients."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Literal


@dataclass(frozen=True)
class GatewayEndpoint:
    profile_id: str
    instance_id: str
    authority_epoch: int
    runtime_protocol: int
    api_origin: str
    supervisor: Literal["none", "systemd", "launchd", "windows", "external"]
    capabilities: frozenset[str]
    # Home whose control socket answers for this endpoint: the profile's own home, or the
    # default multiplexer's root when the profile is served by it.
    control_home: str | None = None
    # Commit the owner BOOTED from (its ``identify`` ``code_sha``); None when it cannot name one.
    # A gateway that outlived ``hermes update`` keeps serving old code, so an attaching client
    # compares this with its own checkout and restarts the owner instead of re-attaching it.
    code_sha: str | None = None
    # The owner was started with ``gateway run --sessions-only`` (the dashboard relay's on-demand
    # gateway): no messaging platforms, no cron ticker. A caller that wants the full gateway replaces it.
    sessions_only: bool = False


@dataclass(frozen=True)
class GatewayDiscovery:
    state: RuntimeState
    endpoint: GatewayEndpoint | None = None
    reason_code: str | None = None
    # Human-readable cause behind a bounded ``reason_code`` when the owner published one (the
    # multiplexer's park reason), or the redacted output tail of a start this call made that died
    # (``runtime_exited``), or the unsafe local control node a discovery refused (path, owner uid or
    # mode, and the fix); never raw peer data.
    detail: str | None = None


def attachable(result: GatewayDiscovery) -> bool:
    """Whether a client may attach to this discovery/ensure verdict.

    ``ready`` owners, plus a restart's after-turn wait (``draining``/``restart_wait``): that owner
    still owns its turns and must stay reachable to answer a parked approval/clarify (#139041).
    Shared by every client bootstrap (``connect_gateway`` and ``gateway_runtime_attach.attach_gateway``)."""
    if result.endpoint is None:
        return False
    from gateway.drain_control import RESTART_WAIT_REASON
    return result.state == "ready" or (result.state == "draining" and result.reason_code == RESTART_WAIT_REASON)


def control_home_for(home: Path, endpoint: GatewayEndpoint | None) -> Path:
    """Home whose control socket mints tickets for *endpoint* (the multiplexer's for a served profile)."""
    if endpoint is not None and endpoint.control_home:
        return Path(endpoint.control_home)
    return home

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
