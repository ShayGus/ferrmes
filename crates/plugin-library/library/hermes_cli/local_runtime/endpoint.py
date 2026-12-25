# Copied from Hermes Agent v1.0.8, file hermes_cli/local_runtime/endpoint.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Endpoint resolution for llamacpp-alias requests (provider integration).

``provider: llamacpp`` with no explicit base_url resolves, in order, to the managed server (state
file), a detected external llama-server, or — during a backend boot race — the managed server once
its state file appears.
"""

from __future__ import annotations

from contextlib import suppress

LLAMACPP_ALIASES = frozenset({"llamacpp", "llama.cpp", "llama-cpp"})


def _state_endpoint() -> dict | None:
    from hermes_cli.local_runtime.recovery import (
        is_modern,
        legacy_recorded_process,
        read_state,
        recorded_process,
    )

    state = read_state()
    base_url = state.get("base_url", "")
    if not isinstance(base_url, str) or not base_url:
        return None
    if is_modern(state):
        if recorded_process(state) is None:
            return None
    else:
        if legacy_recorded_process(state) is None:
            return None
    return {"base_url": base_url, "api_key": state.get("api_key", "")}


def managed_root() -> tuple[str, str] | None:
    """(base_root, api_key) of the managed router, or None. Resolved through the
    ownership-guarded reader, not a raw state-file read: on the shared stable port a foreign
    install's server answers /health for anyone, and a raw read would attach callers to someone
    else's server."""
    with suppress(Exception):
        state = _state_endpoint()
        if state is None:
            return None
        base = str(state.get("base_url", "")).rsplit("/v1", 1)[0]
        return (base, str(state.get("api_key", ""))) if base else None
    return None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
