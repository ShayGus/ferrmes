# Copied from Hermes Agent v1.0.8, file gateway/control_socket.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Gateway control socket — the gateway-owned local coordination surface: a local-only socket answering
versioned JSON verbs (``identify``, ``status``, ``resolve-profile``, ``session-ticket``, ...). A connectable socket with a well-formed ``identify``
answer IS liveness — no PID-reuse heuristics. Never a TCP port: filesystem/pipe ACLs are the auth
boundary. POSIX: ``$HERMES_HOME/gateway.sock`` (or a temp-dir socket + ``gateway.sock.path`` pointer
file when the home path exceeds ``sun_path`` or its filesystem refuses sockets); Windows: named pipe ``\\\\.\\pipe\\hermes-gateway-<hash>``.
Wire contract: ONE request per connection — one JSON line in, one out, then the server closes.
Consumers PREFER the socket and fall back to the state-file/scan layer when it doesn't answer.
"""

from __future__ import annotations

import contextlib
import hashlib
import json
import os
import socket
import sys
import time
from pathlib import Path
from typing import Any, Callable, Optional

CONTROL_PROTOCOL_VERSION = 1
_SOCKET_FILENAME = "gateway.sock"
_POINTER_FILENAME = "gateway.sock.path"
_IS_WINDOWS = sys.platform == "win32"
_MAX_RESPONSE_BYTES = 512 * 1024
_DEFAULT_CLIENT_TIMEOUT = 2.0


def _home_hash(home: Path) -> str:
    return hashlib.sha256(os.path.normcase(str(Path(home).expanduser().resolve(strict=False))).encode("utf-8")).hexdigest()[:16]


def windows_pipe_name(home: Path) -> str:
    """Per-HERMES_HOME named pipe path (Windows transport)."""
    return rf"\\.\pipe\hermes-gateway-{_home_hash(home)}"


def resolve_client_socket_path(home: Path) -> Optional[Path]:
    """Candidate socket path a client should connect to for ``home``, or None. On POSIX an unprivate
    direct socket yields a validated private pointer's target when there is one, else the direct
    path itself. Path discovery only: it does not authenticate the listener."""
    direct = Path(home) / _SOCKET_FILENAME
    with contextlib.suppress(OSError):  # an un-stat-able stale inode (#123761) is absent, not an error
        if direct.exists():
            if not _IS_WINDOWS and direct.lstat().st_mode & 0o077:
                # A shared mount can retain the unusable direct inode after fallback. Without a valid
                # pointer, keep answering with the direct path: a "no gateway" answer would let
                # lifecycle guards skip the live-work check of an older gateway still serving there.
                from hermes_cli.gateway_runtime_discovery import resolve_private_socket_path
                with contextlib.suppress(OSError, ValueError):
                    return resolve_private_socket_path(Path(home).resolve())
            return direct
    with contextlib.suppress(OSError):
        pointer = Path(home) / _POINTER_FILENAME
        target = pointer.read_text(encoding="utf-8-sig").strip() if pointer.is_file() else ""
        if target and Path(target).exists():
            return Path(target)
    return None


def launch_supervisor(identity: dict[str, Any]) -> Optional[str]:
    """What launched the gateway behind an ``identify`` answer (``manual``, ``desktop``, ``systemd``, ...).

    The session runtime protocol folds ``manual`` and ``desktop`` into ``supervisor: "none"``, so the
    launch value rides in ``launch_supervisor``. A gateway that predates that field and answers
    ``"none"`` is ambiguous: None (unknown), never ``manual``.
    """
    for key in ("launch_supervisor", "supervisor"):
        value = identity.get(key)
        if isinstance(value, str) and value and value != "none":
            return value
    return None


def query_gateway_control_checked(
    home: Path,
    verb: str,
    *,
    params: Optional[dict[str, Any]] = None,
    timeout: float = _DEFAULT_CLIENT_TIMEOUT,
    require_absent_pipe: bool = False,
    server_matches: Callable[[int], bool] | None = None,
) -> tuple[Optional[dict[str, Any]], bool]:
    """Like :func:`query_gateway_control`, returning ``(result, reached)``.

    ``reached`` is ``False`` only for non-delivery (absent or refused socket/pipe, including a
    Windows ``server_matches`` refusal before writing any bytes), so non-idempotent callers such as
    ``cron-run-now`` know it is safe to ensure/start a gateway and retry. Once a connection is
    established, any send error, timeout, malformed reply, or ``ok: false`` response returns
    ``(None, True)`` so callers do not send a second copy of a request the gateway may already run.
    With ``require_absent_pipe``, a Windows access refusal is inconclusive, not proof that a
    legacy gateway has no listener. Never raises."""
    payload: dict[str, Any] = {"verb": verb, "id": 1, "protocol": CONTROL_PROTOCOL_VERSION}
    if params:
        payload["params"] = params
    request = json.dumps(payload).encode("utf-8") + b"\n"
    try:
        if _IS_WINDOWS:
            raw, reached = _query_windows_pipe_with_status(
                Path(home), request, timeout, require_absent_pipe=require_absent_pipe, server_matches=server_matches)
        else:
            raw, reached = _query_unix_socket_with_status(Path(home), request, timeout)
    except (OSError, RuntimeError, ValueError):
        return None, True
    if not raw:
        return None, reached
    try:
        response = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError):
        return None, True
    result = response.get("result") if isinstance(response, dict) and response.get("ok") is True else None
    return (result if isinstance(result, dict) else None), True


def query_gateway_control(home: Path, verb: str, *, params: Optional[dict[str, Any]] = None,
                          timeout: float = _DEFAULT_CLIENT_TIMEOUT) -> Optional[dict[str, Any]]:
    """Ask the gateway serving ``home`` a control verb; returns its ``result`` payload. Any failure (no/stale
    socket, timeout, malformed answer, ``ok: false``) returns None so callers fall back to the scan layer.
    ``params`` carries verb arguments (e.g. ``{"old": ..., "new": ...}``). Never raises."""
    return query_gateway_control_checked(home, verb, params=params, timeout=timeout)[0]


def _read_response_line(read: Callable[[], bytes], deadline: float) -> Optional[bytes]:
    """Read chunks until a newline, EOF, deadline, or the size cap (-> None)."""
    chunks: list[bytes] = []
    while time.monotonic() < deadline:
        chunk = read()
        chunks.append(chunk)
        if not chunk or b"\n" in chunk:
            break
        if sum(len(c) for c in chunks) > _MAX_RESPONSE_BYTES:
            return None
    return b"".join(chunks).partition(b"\n")[0] or None


def _query_unix_socket_with_status(home: Path, request: bytes, timeout: float) -> tuple[Optional[bytes], bool]:
    path = resolve_client_socket_path(home)
    if path is None:
        return None, False
    # Pre-connect OSError (FileNotFoundError / ConnectionRefusedError / stale socket) proves zero
    # request bytes were sent. Once connect() succeeds, any send/read timeout or reset is treated
    # as reached so non-idempotent callers do not retry a request the gateway may already run.
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(timeout)
        try:
            sock.connect(str(path))
        except OSError:
            return None, False
        with contextlib.suppress(OSError):
            sock.sendall(request)
            return _read_response_line(lambda: sock.recv(65536), time.monotonic() + timeout), True
    return None, True


def _query_windows_pipe_with_status(
    home: Path, request: bytes, timeout: float, *, require_absent_pipe: bool = False,
    server_matches: Callable[[int], bool] | None = None,
) -> tuple[Optional[bytes], bool]:
    """The native overlapped client checks its deadline per I/O step, but SID verification and the
    connect/peer handshake are still synchronous calls into the pipe. Run the exchange on an
    abandoned-at-deadline worker so a peer that never answers costs ``timeout``, never forever —
    the bound ``_query_unix_socket`` already gets from ``sock.settimeout`` (#132547).

    Returns ``(raw, reached)`` with ``reached=False`` for a missing pipe, or for an access or
    peer refusal before writing unless the caller requires proof of absence."""
    from agent.deadline import run_bounded_sync
    from gateway.runtime_bootstrap_windows import query_runtime_control

    def _exchange() -> tuple[Optional[bytes], bool]:
        try:
            if server_matches is not None:
                return query_runtime_control(home, request, timeout, server_matches=server_matches), True
            return query_runtime_control(home, request, timeout), True
        except FileNotFoundError:
            return None, False
        except PermissionError:
            return None, require_absent_pipe
        except OSError:
            return None, True

    outcome = run_bounded_sync(_exchange, timeout, label="control-pipe")
    return (None, True) if outcome.timed_out else outcome.value


def identify_gateway(home: Path, *, timeout: float = _DEFAULT_CLIENT_TIMEOUT) -> Optional[dict[str, Any]]:
    """Convenience wrapper: ``identify`` the gateway serving ``home``."""
    return query_gateway_control(home, "identify", timeout=timeout)


def pause_gateway_for_update(home: Path, *, timeout: float = _DEFAULT_CLIENT_TIMEOUT,
                             force: bool = False,
                             only_if_draining: bool = False) -> Optional[dict[str, Any]]:
    """Ask the gateway serving ``home`` to restart for an update. Returns the ACK ``{"pausing",
    "already_stopping", "pid", "drain_timeout", "force", "waiting_on"}`` or None when no gateway
    answers (old gateway without the verb, no/dead socket) — the caller then uses the legacy
    signal/tree-kill pause path.

    Default: restart when idle (the gateway keeps serving and never interrupts live work). ``force``
    stops live work now; a gateway that predates it answers without ``"force": true``.
    Step 2 of the socket migration (#92091).
    """
    params: dict[str, Any] = {}
    if force:
        params["force"] = True
    if only_if_draining:
        params["only_if_draining"] = True
    return query_gateway_control(home, "pause-for-update", params=params or None,
                                 timeout=timeout)


def request_unserve_profile(home: Path, name: str, *, follow: bool = False) -> Optional[dict[str, Any]]:
    """``follow`` reads the outcome of the in-flight unserve a ``pending`` answer named."""
    params = {"name": name, "follow": True} if follow else {"name": name}
    return query_gateway_control(home, "unserve-profile", params=params, timeout=8.0)


def request_serve_profile_hot(home: Path, name: str, *, follow: bool = False) -> Optional[dict[str, Any]]:
    """``follow`` reads the outcome of the in-flight serve a ``pending`` answer named."""
    params = {"name": name, "follow": True} if follow else {"name": name}
    return query_gateway_control(home, "serve-profile", params=params, timeout=8.0)


def reload_gateway_plugins(home: Path, *, profile_home: Optional[Path] = None,
                           timeout: float = 30.0) -> Optional[dict[str, Any]]:
    """Ask the gateway serving ``home`` to force plugin re-discovery for ``profile_home`` (default: ``home``)
    and re-wire its live adapters' plugin handlers now (#87770). Returns ``{"reloaded", "plugins",
    "adapters_rewired", "platforms_restarted", ...}`` or None when no gateway answers / it predates the
    verb — callers then fall back to the restart hint. Tools and prompt sections of the reloaded plugin still apply next
    session; only handlers go live."""
    params = {"home": str(profile_home or home)}
    return query_gateway_control(home, "reload-plugins", params=params, timeout=timeout)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
