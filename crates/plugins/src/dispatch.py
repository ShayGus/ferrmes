# The hook dispatch functions are ported from Hermes Agent v1.0.8
# (`gateway/run_inbound_hooks.py`, `gateway/run_inbound_consumer.py`, `gateway/run_adapters.py`, `hermes_cli/plugins.py`).
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""Gateway ingress, command, and platform-event plugin hook dispatch. `dispatch.rs` calls these functions.

`ferrmes_library`, `ferrmes_plugin_manager`, and `ferrmes_gateway_hooks` have to be imported before.
"""

from __future__ import annotations

import asyncio
import concurrent.futures
import contextvars
import json
import logging
from collections.abc import Callable
from datetime import datetime, timezone
from typing import Any

from ferrmes_gateway_hooks import _ASKED_TO_END, _CALLS, _CLOSING, _LOOP
from ferrmes_library import HOME
from ferrmes_plugin_manager import home_scope
from hermes_cli.plugins import ainvoke_hook, has_hook as _has_hook, invoke_hook

_run_logger = logging.getLogger("gateway.run")
_consumer_logger = logging.getLogger("gateway.run_inbound_consumer")
_plugins_logger = logging.getLogger("hermes_cli.plugins")
_adapters_logger = logging.getLogger("gateway.run_adapters")


def _missing(owner: str, name: str) -> NotImplementedError:
    return NotImplementedError(f"ferrmes does not have {owner}.{name} of Hermes v1.0.8 yet")


class _AdapterProxy:
    """Minimal adapter handle passed inside ``gateway.adapters[platform]`` to ``pre_gateway_dispatch``."""

    def __init__(self, platform: str, send_cb: Callable[[str, str, str, str | None, str | None], tuple[bool, str | None, str | None]]):
        self._platform = platform
        self._send_cb = send_cb

    async def send(
        self,
        chat_id: str,
        content: str,
        reply_to: str | None = None,
        metadata: dict[str, Any] | None = None,
    ) -> Any:
        from gateway.platforms.base import SendResult

        metadata_json = json.dumps(metadata) if metadata is not None else None
        ok, message_id, error = await asyncio.to_thread(
            self._send_cb, self._platform, str(chat_id), str(content), reply_to, metadata_json
        )
        return SendResult(success=bool(ok), message_id=message_id, error=error)

    def __getattr__(self, name: str) -> Any:
        raise _missing(f"gateway.adapters[{self._platform!r}]", name)


class _AdaptersMap(dict):
    """Mapping from ``Platform`` (or platform name string) to ``_AdapterProxy``."""

    def __init__(self, platforms: list[str], send_cb: Callable[..., Any]):
        super().__init__()
        from gateway.config import Platform

        self._send_cb = send_cb
        for name in platforms:
            proxy = _AdapterProxy(name, send_cb)
            try:
                self[Platform(name)] = proxy
            except ValueError:
                self[name] = proxy

    def __getitem__(self, key: Any) -> Any:
        if super().__contains__(key):
            return super().__getitem__(key)
        if isinstance(key, str):
            from gateway.config import Platform

            try:
                platform = Platform(key)
                if super().__contains__(platform):
                    return super().__getitem__(platform)
            except ValueError:
                pass
        raise KeyError(key)

    def get(self, key: Any, default: Any = None) -> Any:
        try:
            return self[key]
        except KeyError:
            return default


class _GatewayProxy:
    """Small ``gateway`` object passed to ``pre_gateway_dispatch`` callbacks."""

    def __init__(self, platforms: list[str], send_cb: Callable[..., Any], session_store: Any):
        self.adapters = _AdaptersMap(platforms, send_cb)
        self.session_store = session_store

    def __getattr__(self, name: str) -> Any:
        raise _missing("gateway", name)


class _SessionStoreProxy:
    """Small ``session_store`` object passed to ``pre_gateway_dispatch`` callbacks."""

    def __init__(self, append_cb: Callable[[str, str], None]):
        self._append_cb = append_cb

    def append_to_transcript(self, session_id: str, message: dict[str, Any], skip_db: bool = False) -> None:
        if skip_db:
            return
        self._append_cb(str(session_id), json.dumps(message))

    def __getattr__(self, name: str) -> Any:
        raise _missing("session_store", name)


def _build_message_event(event_json: str) -> Any:
    """Construct a real Hermes ``MessageEvent`` + ``SessionSource`` from serialized Rust fields."""
    from gateway.config import Platform
    from gateway.platforms.event import MessageEvent, MessageType
    from gateway.session import SessionSource

    data = json.loads(event_json)
    src = data["source"]
    platform = Platform(src["platform"])
    source = SessionSource(
        platform=platform,
        chat_id=src["chat_id"],
        chat_name=src.get("chat_name"),
        chat_type=src.get("chat_type", "dm"),
        user_id=src.get("user_id"),
        user_name=src.get("user_name"),
        thread_id=src.get("thread_id"),
        chat_topic=src.get("chat_topic"),
        is_bot=bool(src.get("is_bot", False)),
        message_id=src.get("message_id"),
        profile=src.get("profile"),
    )
    msg_type_raw = data.get("message_type", "text")
    try:
        msg_type = MessageType(msg_type_raw)
    except ValueError:
        msg_type = MessageType.TEXT
    ts_epoch = data.get("timestamp")
    timestamp = (
        datetime.fromtimestamp(float(ts_epoch), tz=timezone.utc)
        if ts_epoch is not None
        else datetime.now(tz=timezone.utc)
    )
    return MessageEvent(
        text=data.get("text", ""),
        message_type=msg_type,
        source=source,
        raw_message=data.get("raw_message"),
        message_id=data.get("message_id"),
        media_urls=list(data.get("media_urls") or ()),
        media_types=list(data.get("media_types") or ()),
        timestamp=timestamp,
        reply_to_message_id=data.get("reply_to_message_id"),
        allow_gateway_control=bool(data.get("allow_gateway_control", True)),
        internal=bool(data.get("internal", False)),
    )


def has_hook(home: str, hook_name: str) -> bool:
    """Whether any loaded plugin in ``home`` registered a callback for ``hook_name``."""
    with home_scope(home):
        return bool(_has_hook(hook_name))


def _start_on_loop(home: str, coro: Any) -> concurrent.futures.Future:
    """Run *coro* on the gateway's asyncio loop under *home*'s ``HOME`` contextvar."""

    async def _wrapped() -> Any:
        if _ASKED_TO_END.is_set() or _CLOSING.is_set():
            coro.close()
            return None
        HOME.set(home)
        task = asyncio.current_task()
        if task is not None:
            _CALLS.add(task)
        try:
            return await coro
        finally:
            if task is not None:
                _CALLS.discard(task)

    return asyncio.run_coroutine_threadsafe(_wrapped(), _LOOP)


def start_pre_gateway_dispatch(
    home: str,
    event_json: str,
    platforms: list[str],
    send_cb: Callable[..., Any],
    append_cb: Callable[..., Any],
) -> concurrent.futures.Future:
    """Schedule ``pre_gateway_dispatch`` on the gateway asyncio loop.

    Resolves to ``("allow", None)``, ``("skip", reason)``, or ``("rewrite", new_text)``.
    """

    async def _run() -> tuple[str, str | None]:
        event = _build_message_event(event_json)
        source = event.source
        store_proxy = _SessionStoreProxy(append_cb)
        gateway_proxy = _GatewayProxy(platforms, send_cb, store_proxy)
        try:
            results = await ainvoke_hook(
                "pre_gateway_dispatch",
                event=event,
                gateway=gateway_proxy,
                session_store=store_proxy,
            )
        except Exception as exc:
            _run_logger.warning("pre_gateway_dispatch invocation failed: %s", exc)
            return ("allow", None)

        for result in results:
            if not isinstance(result, dict):
                continue
            action = result.get("action")
            if action == "skip":
                reason = result.get("reason")
                _run_logger.info(
                    "pre_gateway_dispatch skip: reason=%s platform=%s chat=%s",
                    reason,
                    source.platform.value if source.platform else "unknown",
                    source.chat_id or "unknown",
                )
                return ("skip", str(reason) if reason is not None else None)
            if action == "rewrite":
                new_text = result.get("text")
                if isinstance(new_text, str):
                    return ("rewrite", new_text)
                break
            if action == "allow":
                break
        return ("allow", None)

    return _start_on_loop(home, _run())


def start_post_gateway_admission(
    home: str,
    session_key: str,
    platform: str,
    source_json: str,
    message_id: str,
    text: str,
) -> concurrent.futures.Future:
    """Schedule ``post_gateway_admission`` on the gateway asyncio loop.

    Resolves to ``(consumed: bool, reply: str | None)``.
    """

    async def _run() -> tuple[bool, str | None]:
        try:
            if not _has_hook("post_gateway_admission"):
                return (False, None)
            results = await ainvoke_hook(
                "post_gateway_admission",
                session_key=session_key,
                platform=platform,
                source=json.loads(source_json),
                message_id=message_id,
                text=text,
            )
        except asyncio.CancelledError:
            raise
        except Exception:
            _consumer_logger.warning(
                "post_gateway_admission failed; continuing with the agent turn",
                exc_info=True,
            )
            return (False, None)
        for result in results:
            if isinstance(result, dict) and result.get("action") == "handled":
                reply = result.get("reply")
                _consumer_logger.info(
                    "post_gateway_admission: a plugin handled the message for session %s",
                    session_key,
                )
                return (True, reply if isinstance(reply, str) and reply.strip() else None)
        return (False, None)

    return _start_on_loop(home, _run())


def fire_pre_command(
    home: str,
    surface: str,
    command: str,
    alias_used: str,
    args_raw: str,
    session_key: str,
    platform: str,
) -> None:
    """Fire the observer-only ``pre_command`` hook; never raises.

    Hermes: ``fire_pre_command_hook`` in ``hermes_cli/plugins.py``.
    """

    def _fire() -> None:
        try:
            with home_scope(home):
                if not _has_hook("pre_command"):
                    return
                results = invoke_hook(
                    "pre_command",
                    surface=surface,
                    command=command,
                    alias_used=alias_used,
                    args_raw=args_raw,
                    session_key=session_key,
                    platform=platform,
                )
                for result in results:
                    if isinstance(result, dict) and ("decision" in result or "action" in result):
                        _plugins_logger.debug(
                            "pre_command is observer-only in v1: ignoring directive %r for /%s (surface=%s). "
                            "Use gateway command:<name> hooks for command interception.",
                            result,
                            command,
                            surface,
                        )
        except Exception as exc:
            _plugins_logger.debug("pre_command hook dispatch failed (non-fatal): %s", exc)

    contextvars.Context().run(_fire)


def fire_gateway_platform_event(home: str, event_json: str) -> None:
    """Fire the observer-only ``gateway_platform_event`` hook; never raises.

    Hermes: ``_handle_gateway_platform_event`` in ``gateway/run_adapters.py``.
    """

    def _fire() -> None:
        try:
            with home_scope(home):
                if _has_hook("gateway_platform_event"):
                    invoke_hook("gateway_platform_event", **json.loads(event_json))
        except Exception:
            _adapters_logger.debug("gateway_platform_event hook dispatch failed", exc_info=True)

    contextvars.Context().run(_fire)
