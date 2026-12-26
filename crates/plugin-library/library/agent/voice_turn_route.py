# Copied from Hermes Agent v1.0.8, file agent/voice_turn_route.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-turn model route for voice chat: ``auxiliary.voice_chat``.

A voice turn (CLI voice input, a Desktop/TUI voice conversation, a messaging voice note) can run
on a faster model than the session's main one. The route binds at the end of turn setup, after the
system prompt and session row were built for the main model and after preflight compression
judged the history against the main model's window, and is undone before post-turn work (memory
sync, background review) so nothing outside the turn sees it. A turn whose request would not fit
under the voice model's compression threshold at turn start runs on the main model instead, so
switching to voice never compacts the conversation to suit a smaller model.

Surfaces mark the next turn with ``agent._voice_turn_pending = True``; it is consumed here. GPT-Live
delegations are not voice turns in this sense: the live model already owns the voice layer and
delegates real work to the session's model, which keeps its model and gets no spoken-style note (the
voice-live note already rides the delegation). They still wait on the reply out loud, so a surface
marks them ``agent._voice_reasoning_only_pending = True``: the turn takes the voice effort (shipped
``none``, the lowest valid level where off is refused) and the session's effort comes back after it.
Reasoning off costs native Anthropic a cache split between voice and typed turns; ``""`` inherits.
"""

from __future__ import annotations

from typing import Any


class _SessionRuntimeView:
    """``agent`` with the session's own route and effort in place of a live voice turn's."""

    def __init__(self, agent: Any, state: dict[str, Any]) -> None:
        snapshot = state.get("snapshot") or {}
        own = {name: snapshot[name] for name in
               ("model", "provider", "requested_provider", "base_url", "api_mode") if name in snapshot}
        if "anthropic_base_url" in snapshot:
            own["_anthropic_base_url"] = snapshot["anthropic_base_url"]
        own["reasoning_config"] = state.get("reasoning_config")
        self.__dict__.update(_agent=agent, _own=own)

    def __getattr__(self, name: str) -> Any:
        own = self.__dict__["_own"]
        return own[name] if name in own else getattr(self.__dict__["_agent"], name)


def session_runtime_view(agent: Any) -> Any:
    """What a surface reports or persists as the SESSION's model and effort. Mid voice turn the agent
    runs on the voice route (often reasoning off); reported as the chat's own setting, Desktop adopted
    it into the composer, and every new chat it opened inherited reasoning off."""
    state = getattr(agent, "_voice_route_state", None)
    return _SessionRuntimeView(agent, state) if state else agent

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
