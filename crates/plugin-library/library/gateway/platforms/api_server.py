# Copied from Hermes Agent v1.0.8, file gateway/platforms/api_server.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""OpenAI-compatible API server platform adapter (aiohttp).

Serves /v1/chat/completions, /v1/responses, /v1/models, /v1/capabilities, /api/sessions, /v1/runs, /api/jobs and
/health* (full table: ``APIServerAdapter._http_route_table``); any OpenAI-compatible frontend connects at
http://localhost:8642/v1 with API_SERVER_KEY. Under ``gateway.multiplex_profiles`` secondary profiles live at ``/p/<profile>/...``.
"""

from __future__ import annotations

from contextlib import contextmanager
import os
from typing import Any
from gateway.platforms._shared import coerce_port as _coerce_port

# Default settings
DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8642


def listen_address(extra: dict[str, Any]) -> tuple[str, int]:
    """Host/port the adapter binds: config.yaml ``platforms.api_server`` wins over the env fallbacks.

    Shared with the CLI restart path, which must wait on the SAME address the replacement will
    bind — an env-only reading missed every config.yaml port (#91547).
    """
    host = extra.get("host", os.getenv("API_SERVER_HOST", DEFAULT_HOST))
    raw_port = extra.get("port")
    if raw_port is None:
        raw_port = os.getenv("API_SERVER_PORT", str(DEFAULT_PORT))
    return host, _coerce_port(raw_port, DEFAULT_PORT)


def _release_pending_api_work(adapter, reservation: dict[str, bool]) -> None:
    """Release a pending-work reservation exactly once."""
    if reservation["active"]:
        reservation["active"] = False
        adapter._pending_agent_requests = max(0, adapter._pending_agent_requests - 1)


@contextmanager
def _reserve_pending_api_work(adapter):
    """Keep externally-triggered background work visible across awaits; a handler may detach
    the reservation to a task whose done callback then owns release."""
    reservation = {"active": True, "detached": False}
    adapter._pending_agent_requests += 1
    try:
        yield reservation
    finally:
        if not reservation["detached"]:
            _release_pending_api_work(adapter, reservation)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
