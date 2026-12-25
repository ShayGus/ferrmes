# Copied from Hermes Agent v1.0.8, file agent/anthropic_adapter.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Anthropic Messages API adapter: client construction + the Messages call for Hermes's
OpenAI-style internals. Auth: Console API keys (``sk-ant-api*``/``-usr*``/``-svc*``/``-admin*``) ->
x-api-key; OAuth setup-tokens (``sk-ant-oat*``) and Claude Code credentials -> Bearer + beta header.
Endpoint predicates, payload conversion and credentials live in ``agent/anthropic_{endpoints,
message_convert,credentials}.py``; import them from there."""

import logging
import time
from typing import Any
from agent.anthropic_credentials import _is_oauth_token

logger = logging.getLogger(__name__)
_CLAUDE_CODE_SYSTEM_PREFIX = "You are Claude Code, Anthropic's official CLI for Claude."
_POST_STOP_EOF_DRAIN_SECONDS = 0.05


def _raw_stream_conn_and_releaser(inner: Any) -> tuple[Any, Any]:
    """Return ``(httpcore_conn, stream_with_close)`` for a sync httpx/httpcore stream, if present.
    ``stream_with_close`` is the outermost httpcore stream whose ``close()`` returns the connection
    to the pool."""
    obj = getattr(getattr(inner, "response", None), "stream", None)
    releaser = None
    for _ in range(6):
        if obj is None:
            return None, None
        if releaser is None and getattr(obj, "_pool", None) is not None and callable(getattr(obj, "close", None)):
            releaser = obj
        conn = getattr(obj, "_connection", None)
        if conn is not None:
            return conn, releaser or obj
        nxt = None
        for attr in ("_httpcore_stream", "_stream"):
            candidate = getattr(obj, attr, None)
            if candidate is not None and candidate is not obj:
                nxt = candidate
                break
        obj = nxt
    return None, None


def _drain_eof_briefly(inner: Any, iterator: Any) -> None:
    """Finish reading a compliant HTTP/1.1 server's trailing EOF/zero-chunk so httpx returns the
    socket to the keep-alive pool, enforcing a hard ~50 ms total deadline across every underlying
    read so a proxy that withholds the terminating chunk (or sends heartbeats) never stalls.
    Skipped for HTTP/2 or non-h11 transports so multiplexed streams are never affected."""
    conn, releaser = _raw_stream_conn_and_releaser(inner)
    h11_state = getattr(conn, "_h11_state", None)
    net = getattr(conn, "_network_stream", None)
    orig_read = getattr(net, "read", None)
    if h11_state is None or net is None or not callable(orig_read):
        return
    deadline = time.monotonic() + _POST_STOP_EOF_DRAIN_SECONDS

    def _restore() -> None:
        if net.read is _bounded_read:
            net.read = orig_read

    def _bounded_read(max_bytes: int, timeout: float | None = None) -> bytes:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            _restore()
            raise TimeoutError("post-message_stop EOF drain deadline expired")
        bounded = remaining if timeout is None else min(timeout, remaining)
        return orig_read(max_bytes, timeout=bounded)

    # Restore net.read BEFORE httpcore's stream close() releases the connection back to the pool,
    # even if a buffered zero-chunk finishes without calling _bounded_read.
    orig_close = getattr(releaser, "close", None) if releaser is not None else None
    if callable(orig_close):
        def _close_then_release() -> None:
            _restore()
            releaser.close = orig_close
            orig_close()
        releaser.close = _close_then_release

    net.read = _bounded_read
    try:
        for _ in iterator:
            if time.monotonic() >= deadline:
                break
    except Exception:
        logger.debug("Anthropic stream held open after message_stop; closing without waiting for EOF", exc_info=True)
    finally:
        _restore()
        if callable(orig_close) and getattr(releaser, "close", None) is not orig_close:
            releaser.close = orig_close


class _UsageNormalizingStream:
    """Raw SSE iterator proxy that fills ``usage: null`` before the SDK accumulates it (#60683)
    and ends promptly at ``message_stop``: the message is complete there, so an endpoint that
    holds the body open cannot stall a finished reply until a read/stale timeout fires, while a
    brief EOF drain preserves HTTP keep-alive reuse for compliant servers."""

    def __init__(self, inner):
        self._inner = inner

    def __getattr__(self, name):
        return getattr(self._inner, name)

    def __iter__(self):
        # Lazy: the SDK import is deliberately kept off module import (see _anthropic_sdk).
        from anthropic.types import MessageDeltaUsage, Usage
        output_tokens = 0
        it = iter(self._inner)
        for event in it:
            etype = getattr(event, "type", None)
            if etype == "message_start":
                message = getattr(event, "message", None)
                usage = getattr(message, "usage", None)
                if message is not None and usage is None:
                    message.usage = Usage(input_tokens=0, output_tokens=0)
                elif usage is not None:
                    output_tokens = getattr(usage, "output_tokens", 0) or 0
            elif etype == "message_delta" and getattr(event, "usage", None) is None:
                # accumulate_event() assigns delta output_tokens unconditionally; carry
                # message_start's count forward instead of clobbering it with 0.
                event.usage = MessageDeltaUsage(output_tokens=output_tokens)
            yield event
            if etype == "message_stop":
                _drain_eof_briefly(self._inner, it)
                return


def normalize_stream_usage(message_stream: Any) -> Any:
    """Normalize ``usage: null`` events (#60683) and end promptly at ``message_stop``.

    Anthropic-compatible providers (MiniMax) send ``usage: null`` on message_start and/or
    message_delta; the SDK's accumulate_event() then dies on ``usage.output_tokens`` mid-
    iteration. Also ends iteration after ``message_stop`` with a brief EOF drain for keep-alive
    reuse (see ``_UsageNormalizingStream``). Wraps ``MessageStream._raw_stream`` in place."""
    raw = getattr(message_stream, "_raw_stream", None)
    if raw is None or not hasattr(raw, "__iter__"):
        return message_stream
    message_stream._raw_stream = _UsageNormalizingStream(raw)
    return message_stream

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
