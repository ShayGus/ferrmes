# Copied from Hermes Agent v1.0.8, file tools/computer_use/cua_backend_session.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""cua-driver MCP session plumbing: the asyncio bridge thread and the lazily-started, self-healing
``_CuaDriverSession`` (MCP transport with a ``cua-driver call`` CLI fallback). Config/policy
helpers are looked up lazily through the facade."""

from __future__ import annotations

import asyncio
import base64
import contextlib
import json
import logging
import os
import threading
from typing import Any, Optional
from hermes_cli._subprocess_compat import windows_hide_flags
from tools.computer_use.cua_backend_parse import _tool_envelope

logger = logging.getLogger("tools.computer_use.cua_backend")


class _AsyncBridge:
    """Runs one asyncio loop on a daemon thread; marshals coroutines from the caller."""

    def __init__(self) -> None:
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._thread: Optional[threading.Thread] = None
        self._ready = threading.Event()

    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._ready.clear()

        def _run() -> None:
            self._loop = asyncio.new_event_loop()
            asyncio.set_event_loop(self._loop)
            self._ready.set()
            try:
                self._loop.run_forever()
            finally:
                with contextlib.suppress(Exception):
                    self._loop.close()

        self._thread = threading.Thread(target=_run, daemon=True, name="cua-driver-loop")
        self._thread.start()
        if not self._ready.wait(timeout=5.0):
            raise RuntimeError("cua-driver asyncio bridge failed to start")

    def run(self, coro, timeout: Optional[float] = 30.0) -> Any:
        from agent.async_utils import safe_schedule_threadsafe
        alive = self._loop is not None and self._thread is not None and self._thread.is_alive()
        fut = safe_schedule_threadsafe(coro, self._loop) if alive else None  # closes the coroutine on failure
        if fut is None:
            if asyncio.iscoroutine(coro):
                coro.close()  # no-op when safe_schedule_threadsafe already closed it
            raise RuntimeError("cua-driver bridge not started")
        return fut.result(timeout=timeout)

    def stop(self) -> None:
        if self._loop and self._loop.is_running():
            self._loop.call_soon_threadsafe(self._loop.stop)
        if self._thread:
            self._thread.join(timeout=2.0)
        self._thread = self._loop = None


_CLI_ATTEMPTS = 4  # CLI fallback transport retries (backoff 0.5s doubling)
_NO_JSON = object()


def cli_json(out: str, err: str, name: str) -> Any:
    """The JSON value a ``cua-driver call`` printed (``_NO_JSON`` when it printed none yet: an EAGAIN warning,
    empty output). "daemon is not running" raises: the CLI needs a daemon socket. Shared by the local CLI
    transport and the user's-computer transport (``cua_backend_device``), which runs the same command there."""
    if "daemon is not running" in out or "daemon is not running" in err:
        raise RuntimeError(f"cua-driver CLI fallback for {name} unavailable: the "
                           "machine-wide cua-driver daemon is not running (the "
                           "CLI transport requires it; the MCP runtime does not).")
    start = min((i for i in (out.find("{"), out.find("[")) if i != -1), default=-1)
    with contextlib.suppress(json.JSONDecodeError):
        if start != -1:
            return json.loads(out[start:])
    return _NO_JSON


def _cli_run_json(cmd: list[str], env: dict[str, str], name: str, timeout: float) -> Any:
    """Run ``cua-driver call`` with backoff until it prints JSON; return the parsed value. "daemon is not running"
    is PERMANENT for this invocation (the CLI needs the machine-wide daemon socket, which Linux installs typically
    never start) -> fail fast, no ~3.5s backoff."""
    import subprocess as _subprocess
    import time as _time

    backoff, last_err = 0.5, ""
    for attempt in range(_CLI_ATTEMPTS):
        try:
            proc = _subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                                   timeout=max(15.0, timeout), creationflags=windows_hide_flags(), env=env,
                                   stdin=_subprocess.DEVNULL, check=False)
        except Exception as e:  # pragma: no cover - subprocess spawn failure
            raise RuntimeError(f"cua-driver CLI fallback for {name} failed to spawn: {e}") from e
        out, err = (proc.stdout or "").strip(), proc.stderr or ""
        last_err = out[:200] or err[:200]
        parsed = cli_json(out, err, name)
        if parsed is not _NO_JSON:
            return parsed
        if attempt < _CLI_ATTEMPTS - 1:  # no JSON (EAGAIN warning / empty) — retry with backoff
            logger.warning("cua-driver CLI fallback for %s got no JSON (attempt %d/%d); "
                           "retrying in %.1fs", name, attempt + 1, _CLI_ATTEMPTS, backoff)
            _time.sleep(backoff)
            backoff *= 2
    raise RuntimeError(f"cua-driver CLI fallback for {name} returned no JSON after "
                       f"{_CLI_ATTEMPTS} attempts: {last_err}")


def _cli_result(parsed: Any, shot_file: Optional[str]) -> dict[str, Any]:
    """Remap a ``cua-driver call`` JSON body into the ``_extract_tool_result`` shape (no ``image_mime_types`` key)."""
    if not isinstance(parsed, dict):
        return _tool_envelope(None, [], None, False)
    # In-band logical failures with exit 0 must still fail closed.
    is_error = parsed.get("isError") is True or parsed.get("is_error") is True
    shot = parsed.get("screenshot_png_b64")
    # Otherwise the screenshot was routed to a file (ours or the daemon's choice).
    fpath = parsed.get("screenshot_file_path") or shot_file
    if not shot and fpath and os.path.exists(fpath):
        try:
            with open(fpath, "rb") as fh:
                shot = base64.b64encode(fh.read()).decode("ascii")
        except Exception as e:
            logger.debug("cua-driver CLI fallback: failed reading %s: %s", fpath, e)
    data: Any = parsed.get("tree_markdown")
    if data is not None and parsed.get("element_count") is not None:
        data = f"{parsed['element_count']} elements\n{data}"
    return _tool_envelope(data, [shot] if shot else [], parsed, is_error)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
