# Copied from Hermes Agent v1.0.8, file plugins/platforms/whatsapp/adapter.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""WhatsApp platform adapter (Baileys bridge): a Node.js bridge process runs the WhatsApp Web
client; messages are polled over a local HTTP API and responses are posted back through it."""

# From here to the next line of dashes: the own version of ferrmes, from own/plugins/platforms/whatsapp/adapter.py.
# The bridge of ferrmes runs inside the gateway, so bridge.pid can name the gateway. Hermes would end it. Everything else
# is as in Hermes.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _is_ferrmes(pid):
    try:
        program = os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return False
    return os.path.basename(program).startswith("ferrmes")


def _kill_stale_bridge_by_pidfile(session_path: Path) -> None:  # noqa: F821 (the copied part below has it)
    """Kill an orphaned bridge recorded in ``bridge.pid``, after :func:`_bridge_pid_is_ours`."""
    from gateway.status import _pid_exists
    from plugins.platforms.whatsapp.adapter import _bridge_pid_is_ours, _read_bridge_pidfile, _unlink_quietly
    from plugins.platforms.whatsapp.adapter import _IS_WINDOWS, _SIGKILL, _wait_pids_exit, logger
    pid_file = session_path / "bridge.pid"
    if not pid_file.exists():
        return
    pid, recorded_start, _ = _read_bridge_pidfile(session_path)
    if pid is None:
        _unlink_quietly(pid_file)
        return
    if _is_ferrmes(pid):
        return
    if _bridge_pid_is_ours(pid, recorded_start):
        with suppress(OSError):  # ProcessLookupError / PermissionError included
            os.kill(pid, signal.SIGTERM)
            logger.info("[whatsapp] Killed stale bridge PID %d from pidfile", pid)
        if not _IS_WINDOWS:
            if _wait_pids_exit([pid]) and _bridge_pid_is_ours(pid, recorded_start):
                with suppress(OSError):
                    os.kill(pid, _SIGKILL)
                    logger.warning("[whatsapp] SIGKILLed stale bridge PID %d after it ignored SIGTERM", pid)
                # It may hold this session's WhatsApp socket on another port: let it die before a respawn.
                _wait_pids_exit([pid], timeout=1.0)
    elif _pid_exists(pid):
        reason = ("legacy pidfile lacks a start-time fingerprint and cmdline substring evidence can name a stranger"
                  if recorded_start is None else "it is no longer the bridge (recycled onto an unrelated process)")
        logger.warning("[whatsapp] Not killing pidfile PID %d: %s; "
                       "skipping to avoid killing a stranger.", pid, reason)
    _unlink_quietly(pid_file)
# ----------------------------------------------------------------------------------------------------

import logging
import os
import platform
import signal
from contextlib import suppress
from pathlib import Path
from typing import Optional, Any
from hermes_constants import get_hermes_dir

_IS_WINDOWS = platform.system() == "Windows"
logger = logging.getLogger(__name__)


def _session_dir(extra) -> Path:
    """Absolute session dir: --session, bridge.pid and every /health ``session`` comparison (gateway and standalone
    sends) share this one string, or a gateway restarted from another cwd would see its own bridge as foreign."""
    return Path(os.path.abspath(os.path.expanduser(str((extra or {}).get(
        "session_path", get_hermes_dir("platforms/whatsapp/session", "whatsapp/session"))))))


# SIGTERM is a request: the old bridge may take seconds to exit (or ignore it), and the next
# spawn used to die on EADDRINUSE while the port was still bound. Grace before SIGKILL, and
# how long connect() waits for the port to actually come free after a kill.
_SIGTERM_GRACE_S = 5.0
_SIGKILL = getattr(signal, "SIGKILL", signal.SIGTERM)  # escalation paths below are POSIX-only


def _pids_alive(pids: list) -> list:
    """The subset of *pids* still running. ``_pid_exists`` reports zombies dead (an exited but
    unreaped bridge holds no socket), and never sends a real signal on Windows."""
    from gateway.status import _pid_exists
    return [pid for pid in pids if _pid_exists(pid)]


def _wait_pids_exit(pids: list, timeout: Optional[float] = None) -> list:
    """Poll until every pid in *pids* is gone (SIGTERM handlers get grace); returns the survivors."""
    import time
    if timeout is None:
        timeout = _SIGTERM_GRACE_S
    deadline = time.monotonic() + timeout
    alive = _pids_alive(pids)
    while alive and time.monotonic() < deadline:
        time.sleep(0.1)
        alive = _pids_alive(pids)
    return alive


def _bridge_pid_is_ours(pid: int, expected_start) -> bool:
    """``pid`` alive AND still our bridge: kernel start time (definitive); fail closed without it.

    Legacy pidfiles record only the PID. The old fallback accepted a ``node`` + session-path cmdline
    substring as kill evidence — but a log tail, editor, or grep that merely *mentions* the session
    path matches that same substring (#116883), so a legacy pidfile could signal a stranger. Without
    a start-time fingerprint the caller must reap via the bridge-port scan instead.
    """
    from gateway import status
    if not status._pid_exists(pid):
        return False
    if expected_start is None:
        return False
    return status.get_process_start_time(pid) == expected_start


def _unlink_quietly(path: Path) -> None:
    with suppress(OSError):
        path.unlink()


def _read_bridge_pidfile(session_path: Path) -> tuple:
    """``(pid, kernel_start_time, port)`` from ``bridge.pid``; all ``None`` when absent or unparseable.
    Line 1 = pid, optional line 2 = kernel start time, optional line 3 = the ``--port`` it was spawned
    with (legacy files: pid only, or pid + start time)."""
    pid_file = session_path / "bridge.pid"
    if not pid_file.exists():
        return None, None, None
    try:
        lines = [ln.strip() for ln in pid_file.read_text(encoding="utf-8-sig").split("\n")]
        pid = int(lines[0])
        recorded_start = int(lines[1]) if len(lines) > 1 and lines[1] else None
        recorded_port = int(lines[2]) if len(lines) > 2 and lines[2] else None
    except (ValueError, OSError, TypeError, IndexError):
        return None, None, None
    return pid, recorded_start, recorded_port


_BRIDGE_TOKEN_FILE = ".bridge-token"


def _read_bridge_token(session_path: Path) -> str:
    """The persisted secret, or "" — standalone senders never mint one (a bridge spawned without it would not know it)."""
    with suppress(OSError):
        return (session_path / _BRIDGE_TOKEN_FILE).read_text(encoding="utf-8-sig").strip()
    return ""


def _bridge_auth_headers(token: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {token}"}


def _bridge_auth_proof(token: str, challenge: str) -> str:
    import hashlib
    import hmac
    return hmac.new(token.encode("utf-8"), challenge.encode("utf-8"), hashlib.sha256).hexdigest()


async def _authenticated_bridge_health(session, base_url: str, token: str, timeout) -> tuple[bool, Any]:
    """Prove the listener on *base_url* holds *token* BEFORE sending it, then GET /health with the bearer.

    ``GET /auth-proof`` carries only a fresh nonce; the listener answers HMAC(token, nonce). A process that bound the
    port first (the impersonation in #83395) cannot forge that, and never sees the secret. Returns ``(http_200, json)``
    exactly like a plain health probe; an unauthenticated or wrong-proof listener is ``(False, None)``.
    Connection errors and timeouts propagate (no answer is no identity evidence either way)."""
    import hmac
    import secrets

    import aiohttp
    challenge = secrets.token_urlsafe(24)
    async with session.get(f"{base_url}/auth-proof", headers={"X-Hermes-Bridge-Challenge": challenge}, timeout=timeout) as resp:
        if resp.status != 200:
            return False, None
        try:
            proof = (await resp.json()).get("authProof")
        except TimeoutError:
            raise
        except (aiohttp.ClientError, ValueError, AttributeError):  # non-JSON / non-object body
            return False, None
    # Compared as bytes: str compare_digest raises TypeError on non-ASCII, which would read as "no answer".
    expected = _bridge_auth_proof(token, challenge).encode("utf-8")
    if not (isinstance(proof, str) and hmac.compare_digest(proof.encode("utf-8", "surrogatepass"), expected)):
        return False, None
    async with session.get(f"{base_url}/health", headers=_bridge_auth_headers(token), timeout=timeout) as resp:
        if resp.status != 200:
            return False, None
        try:
            return True, await resp.json()
        except TimeoutError:
            raise  # a body that never arrives is no answer, the same as headers that never arrive
        except (aiohttp.ClientError, ValueError):
            return True, None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
