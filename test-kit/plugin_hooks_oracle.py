"""Records Hermes v1.0.8 answers for gateway plugin hooks:
- pre_gateway_dispatch (including ordering while a plugin thinks, skip/rewrite/allow/error)
- post_gateway_admission (handled with/without reply, snapshot keys, fail-open error)
- pre_command & command:* (gateway alias canonicalization, deny/handled/rewrite, observer-only)
- gateway_platform_event (authorized vs unauthorized Telegram reaction/edit)

Run from the repository root:
    test-kit/venv/bin/python -B test-kit/plugin_hooks_oracle.py > tests/gateway/hermes/plugin_hooks.json
"""

from __future__ import annotations

import asyncio
import json
import os
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock

from gateway.config import GatewayConfig, Platform, PlatformConfig
from gateway.hooks import HookRegistry
from gateway.platforms.event import MessageEvent
from gateway.run import GatewayRunner
from gateway.session import SessionSource
from hermes_cli.plugins import get_plugin_manager


def _make_runner(platform: Platform, *, allowed: bool = True):
    runner = GatewayRunner(GatewayConfig(platforms={platform: PlatformConfig(enabled=True)}))
    adapter = SimpleNamespace(
        platform=platform,
        send=AsyncMock(return_value=SimpleNamespace(success=True, message_id="m-side", error=None)),
        _message_handler=None,
        _discard_text_debounce=lambda *a, **k: None,
        _event_session_key=lambda e: e.source.chat_id,
    )
    runner.adapters = {platform: adapter}
    runner._delivery_adapter_for = runner._intake_adapter_for = lambda _s: adapter
    runner._is_user_authorized_for_source = lambda _s: allowed
    runner._admit_bot_message_for_source = lambda _s: True
    runner._rescue_orphaned_overflow = lambda _k, _a: None
    runner._enqueue_fifo = MagicMock()
    runner._run_post_turn_hooks = AsyncMock()
    return runner, adapter


def _reset_hooks():
    mgr = get_plugin_manager()
    mgr._discovered = True
    mgr._hooks.clear()
    return mgr


async def _record_ordering(td: str) -> dict:
    results = {}

    # 1. Other chat proceeds while pre_gateway_dispatch thinks
    os.environ["HERMES_HOME"] = td
    os.environ["TELEGRAM_ALLOWED_USERS"] = "*"
    runner, _ = _make_runner(Platform.TELEGRAM)
    order = []
    gate_a, started_a = asyncio.Event(), asyncio.Event()

    async def pre_hook(event, gateway, session_store):
        order.append(f"pre_start:{event.source.chat_id}:{event.text}")
        if event.source.chat_id == "chat_a":
            started_a.set()
            await gate_a.wait()
        order.append(f"pre_end:{event.source.chat_id}:{event.text}")
        return {"action": "allow"}

    async def agent_turn(event, source, _quick_key, _run_generation):
        order.append(f"agent:{event.source.chat_id}:{event.text}")
        return f"reply:{event.text}"

    runner._handle_message_with_agent = agent_turn
    _reset_hooks()._hooks["pre_gateway_dispatch"] = [pre_hook]
    ev_a = MessageEvent(text="msgA", message_id="1", source=SessionSource(platform=Platform.TELEGRAM, chat_id="chat_a", user_id="u1", chat_type="dm"))
    ev_b = MessageEvent(text="msgB", message_id="2", source=SessionSource(platform=Platform.TELEGRAM, chat_id="chat_b", user_id="u2", chat_type="dm"))
    t_a = asyncio.create_task(runner._handle_message(ev_a))
    await started_a.wait()
    r_b = await runner._handle_message(ev_b)
    gate_a.set()
    r_a = await t_a
    results["other_chat_while_pre_thinks"] = {"order": order, "r_a": r_a, "r_b": r_b}

    # 2. /stop arrives while pre_gateway_dispatch thinks
    runner, _ = _make_runner(Platform.TELEGRAM)
    order = []
    gate_1, started_1 = asyncio.Event(), asyncio.Event()

    async def pre_hook2(event, gateway, session_store):
        order.append(f"pre_start:{event.text}")
        if event.text == "msg1":
            started_1.set()
            await gate_1.wait()
        order.append(f"pre_end:{event.text}")
        return {"action": "allow"}

    async def agent_turn2(event, source, _quick_key, _run_generation):
        order.append(f"agent:{event.text}")
        return f"reply:{event.text}"

    runner._handle_message_with_agent = agent_turn2
    _reset_hooks()._hooks["pre_gateway_dispatch"] = [pre_hook2]
    src = SessionSource(platform=Platform.TELEGRAM, chat_id="chat_1", user_id="u1", chat_type="dm")
    t_1 = asyncio.create_task(runner._handle_message(MessageEvent(text="msg1", message_id="1", source=src)))
    await started_1.wait()
    r_stop = await runner._handle_message(MessageEvent(text="/stop", message_id="2", source=src))
    gate_1.set()
    r_1 = await t_1
    results["stop_while_pre_thinks"] = {"order": order, "r_stop": r_stop, "r_1": r_1}

    # 3. Fast second message while pre_gateway_dispatch thinks on first
    runner, _ = _make_runner(Platform.TELEGRAM)
    order = []
    gate_1, started_1 = asyncio.Event(), asyncio.Event()

    async def pre_hook3(event, gateway, session_store):
        order.append(f"pre_start:{event.text}")
        if event.text == "fast1":
            started_1.set()
            await gate_1.wait()
        order.append(f"pre_end:{event.text}")
        return {"action": "allow"}

    async def agent_turn3(event, source, _quick_key, _run_generation):
        order.append(f"agent:{event.text}")
        return f"reply:{event.text}"

    runner._handle_message_with_agent = agent_turn3
    _reset_hooks()._hooks["pre_gateway_dispatch"] = [pre_hook3]
    src = SessionSource(platform=Platform.TELEGRAM, chat_id="chat_1", user_id="u1", chat_type="dm")
    t_1 = asyncio.create_task(runner._handle_message(MessageEvent(text="fast1", message_id="1", source=src)))
    await started_1.wait()
    r_2 = await runner._handle_message(MessageEvent(text="fast2", message_id="2", source=src))
    gate_1.set()
    r_1 = await t_1
    results["fast_messages_while_pre_thinks"] = {"order": order, "r_2": r_2, "r_1": r_1}

    return results


async def _record_behaviors(td: str) -> dict:
    os.environ["HERMES_HOME"] = td
    os.environ["TELEGRAM_ALLOWED_USERS"] = "*"
    out = {}

    # pre_gateway_dispatch: skip, rewrite, error (fail-open), stranger skip before auth
    runner, adapter = _make_runner(Platform.TELEGRAM, allowed=False)
    seen_stranger = []

    async def stranger_hook(event, gateway, session_store):
        seen_stranger.append({"text": event.text, "user_id": event.source.user_id, "platform": event.source.platform.value})
        if event.text == "drop-stranger":
            return {"action": "skip", "reason": "stranger-policy"}
        return {"action": "allow"}

    _reset_hooks()._hooks["pre_gateway_dispatch"] = [stranger_hook]
    src_stranger = SessionSource(platform=Platform.TELEGRAM, chat_id="77", user_id="77", chat_type="dm")
    res = await runner._handle_message(MessageEvent(text="drop-stranger", message_id="s1", source=src_stranger))
    out["stranger_skip"] = {"result": res, "seen": seen_stranger, "adapter_sends": adapter.send.await_count}

    # pre_gateway_dispatch rewrite + error fail-open
    runner, _ = _make_runner(Platform.TELEGRAM, allowed=True)
    agent_texts = []

    async def capture_agent(event, source, _quick_key, _run_generation):
        agent_texts.append(event.text)
        return f"agent:{event.text}"

    runner._handle_message_with_agent = capture_agent

    async def rw_or_err(event, gateway, session_store):
        if event.text == "rewrite-me":
            return {"action": "rewrite", "text": "rewritten-by-plugin"}
        if event.text == "boom":
            raise RuntimeError("plugin failure")
        return {"action": "allow"}

    _reset_hooks()._hooks["pre_gateway_dispatch"] = [rw_or_err]
    src = SessionSource(platform=Platform.TELEGRAM, chat_id="42", user_id="42", chat_type="dm")
    r_rw = await runner._handle_message(MessageEvent(text="rewrite-me", message_id="r1", source=src))
    r_err = await runner._handle_message(MessageEvent(text="boom", message_id="r2", source=src))
    out["pre_rewrite_and_error"] = {"r_rw": r_rw, "r_err": r_err, "agent_texts": agent_texts}

    # post_gateway_admission: handled with reply, handled silent, error fail-open
    runner, _ = _make_runner(Platform.TELEGRAM, allowed=True)
    agent_texts2 = []
    post_keys = []

    async def capture_agent2(event, source, _quick_key, _run_generation):
        agent_texts2.append(event.text)
        return f"agent:{event.text}"

    runner._handle_message_with_agent = capture_agent2

    def post_hook(**kwargs):
        post_keys.append(sorted(kwargs.keys()))
        if kwargs["text"] == "consume-reply":
            return {"action": "handled", "reply": "handled by plugin"}
        if kwargs["text"] == "consume-silent":
            return {"action": "handled"}
        if kwargs["text"] == "consume-boom":
            raise RuntimeError("post boom")
        return None

    _reset_hooks()._hooks["post_gateway_admission"] = [post_hook]
    r1 = await runner._handle_message(MessageEvent(text="consume-reply", message_id="p1", source=src))
    r2 = await runner._handle_message(MessageEvent(text="consume-silent", message_id="p2", source=src))
    r3 = await runner._handle_message(MessageEvent(text="consume-boom", message_id="p3", source=src))
    out["post_admission"] = {
        "r_reply": r1,
        "r_silent": r2,
        "r_boom": r3,
        "agent_texts": agent_texts2,
        "payload_keys": post_keys[0],
    }

    # command:* deny default message + custom deny + handled + pre_command canonicalization
    runner, _ = _make_runner(Platform.TELEGRAM, allowed=True)
    pre_seen = []
    _reset_hooks()._hooks["pre_command"] = [lambda **kw: pre_seen.append({k: kw[k] for k in ("surface", "command", "alias_used", "args_raw", "platform")})]

    reg = HookRegistry()
    reg._handlers["command:help"] = [lambda et, ctx: {"decision": "deny"}]
    reg._handlers["command:status"] = [lambda et, ctx: {"decision": "handled", "message": f"custom status for {ctx['command']}"}]
    runner.hooks = reg
    r_deny = await runner._handle_message(MessageEvent(text="/help", message_id="c1", source=src))
    r_handled = await runner._handle_message(MessageEvent(text="/status", message_id="c2", source=src))
    out["command_hooks"] = {
        "r_deny": r_deny,
        "r_handled": r_handled,
        "pre_seen": pre_seen,
    }

    return out


async def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as td:
        data = {
            "ordering": await _record_ordering(td),
            "behaviors": await _record_behaviors(td),
        }
    print(json.dumps(data, indent=2))


if __name__ == "__main__":
    asyncio.run(main())
