# Copied from Hermes Agent v1.0.8, file gateway/platforms/_shared.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cross-adapter helpers shared by gateway/platforms/* and plugins/platforms/*.

Kept dependency-light (stdlib + ``agent.secret_scope``) so every adapter can
import it at module top level without cycles.
"""

from __future__ import annotations

import hmac
import ipaddress
import json
import logging
import sys
import time
from dataclasses import field
from typing import Any, Callable
from gateway.bridged_env import BRIDGED_ENV_MARKER_PREFIX, bridged_env_digest, bridged_text, check_bridged_env

logger = logging.getLogger(__name__)
# How far a signed webhook/callback timestamp may drift from now (either way) before the request is
# treated as a replay. Providers retry within seconds; per-message dedup caches expire long before
# a captured request stops verifying, so the signature alone never bounds replay.
WEBHOOK_REPLAY_WINDOW_SECONDS = 300


def bearer_token(authorization: str) -> str:
    """Token of an ``Authorization: Bearer <token>`` field; ``""`` for any other scheme or none."""
    return authorization[7:].strip() if authorization.startswith("Bearer ") else ""


def secrets_match(provided: Any, expected: Any) -> bool:
    """Timing-safe equality of a remote-supplied secret or signature against the configured one.

    Fails closed on a missing/non-str value or an unset ``expected``. Compared as UTF-8 bytes with
    ``surrogatepass``: ``compare_digest`` raises TypeError on non-ASCII str, and aiohttp
    surrogate-escapes undecodable header bytes, which a plain ``.encode()`` turns into a 500.
    """
    if not isinstance(provided, str) or not isinstance(expected, str) or not expected:
        return False
    return hmac.compare_digest(provided.encode("utf-8", "surrogatepass"), expected.encode("utf-8", "surrogatepass"))


def timestamp_fresh(raw: Any, window: float = WEBHOOK_REPLAY_WINDOW_SECONDS) -> bool:
    """True when epoch-seconds *raw* lies within *window* of now; unparseable → False."""
    try:
        return abs(time.time() - int(raw)) <= window
    except (TypeError, ValueError, OverflowError):
        return False


def decode_json_list_literal(raw):
    """Decode a JSON-encoded allowlist written by ``hermes config set``.

    String-typed defaults keep list literals verbatim on write (``allowed_chats`` is
    declared as ``""``), so the config can hold ``'["-100","-200"]'`` as a string.
    Malformed JSON passes through unchanged and keeps the legacy comma-split path.
    """
    if isinstance(raw, str) and raw.lstrip()[:1] == "[":
        try:
            loaded = json.loads(raw)
        except ValueError:
            return raw
        if isinstance(loaded, list):
            return loaded
    return raw


def bridged_env_marker(name: str) -> str:
    return f"{BRIDGED_ENV_MARKER_PREFIX}{name}"


def gate_config_version(home: Any = None) -> tuple:
    """Change signature of *home*'s config.yaml (default: the active home) plus the managed overlay's."""
    from pathlib import Path

    from hermes_cli.config_backend import config_cache_version_or_none, config_version_or_none, get_config_backend
    from hermes_cli.managed_scope import get_managed_dir
    from hermes_constants import get_hermes_home

    home = get_hermes_home() if home is None else Path(home)
    managed = get_managed_dir()
    managed_sig = None
    if managed is not None and get_config_backend().honors_managed_config():
        managed_sig = config_version_or_none(managed / "config.yaml")
    return str(home), config_cache_version_or_none(home / "config.yaml"), managed_sig


def mark_live_gate_baseline(adapter: Any) -> None:
    """Record, on the adapter's first connect, which config the connect-time gate copy came from.
    A reconnect keeps the first baseline so an edit made before it is still picked up. The
    baseline's home is the adapter's OWNING profile: every later refresh reads that home.

    Only a config ``load_gateway_config()`` stamped has a known source. Any other (``gateway
    --config <file>``, a programmatic config) keeps its loaded gates: refreshing it from a home
    config.yaml would replace the operator's chosen policy with a file it never came from."""
    if getattr(adapter, "_live_gate_version", None) is None:
        loaded = getattr(getattr(adapter, "config", None), "loaded_version", None)
        adapter._live_gate_version = loaded if loaded is not None else ()


# Transport errors raised before a request is written: the connection (or a pool slot) was never
# obtained. Matched by class name so this module stays free of httpx/aiohttp imports. A read or
# write timeout, a reset, or any server answer is NOT here: the request may have been delivered.
_NEVER_LEFT_ERRORS = frozenset({
    "ConnectError", "ConnectTimeout", "PoolTimeout",  # httpx
    "ClientConnectorError", "ClientConnectorDNSError", "ClientProxyConnectionError",  # aiohttp
    "ConnectionTimeoutError", "ConnectionRefusedError"})


def request_never_left(exc: BaseException) -> bool:
    """True when ``exc`` (or a cause it wraps) proves the request was never sent."""
    seen: set[int] = set()
    stack: list[BaseException] = [exc]
    while stack:
        cur = stack.pop()
        if id(cur) in seen:
            continue
        seen.add(id(cur))
        if any(cls.__name__ in _NEVER_LEFT_ERRORS for cls in type(cur).__mro__):
            return True
        stack.extend(x for x in (cur.__cause__, cur.__context__) if x is not None)
    return False


# What a standalone send put in the chat, as ``delivery_state`` reads it off a result dict. Only
# NONE licenses a whole-payload replay; PARTIAL carries the ids that landed in
# ``delivered_message_ids``; UNCERTAIN is a request that may have landed without a receipt.
DELIVERED, PARTIAL, UNCERTAIN, NONE = "delivered", "partial", "uncertain", "none"


class DeliveryOutcome:
    """The delivery record of ONE logical standalone send, across every attempt, endpoint and
    chunk. A sender marks each receipt (``landed``) and each attempt that may have reached the chat
    without one (``ambiguous``, e.g. a 5xx it then retried); ``failure`` reads the whole history, so
    a final connect error can never erase an earlier possibly delivered attempt."""

    def __init__(self) -> None:
        self.message_ids: list[str] = []
        self.has_landed = False
        self.is_ambiguous = False

    def landed(self, message_id: Any = None) -> None:
        self.has_landed = True
        if message_id is not None:
            self.message_ids.append(str(message_id))

    def ambiguous(self) -> None:
        self.is_ambiguous = True

    def split_fields(self) -> dict:
        """Success-envelope fields of a send split into several messages: every landed id."""
        return {"delivered_message_ids": list(self.message_ids)} if len(self.message_ids) > 1 else {}

    def failure(self, error: dict, *, never_sent: bool = False) -> dict:
        """``error`` stamped with this send's state. ``never_sent`` = the FINAL failure proves its own
        request never left or was refused; it means NONE only when nothing earlier landed or may have.
        An ``error`` already stamped by an inner sender keeps what IT saw landing or maybe landing."""
        inner = error.get("delivery")
        ids = list(dict.fromkeys([*self.message_ids, *delivered_message_ids(error)]))
        if self.has_landed or ids or inner == PARTIAL:
            state = PARTIAL
        else:
            state = UNCERTAIN if self.is_ambiguous or inner == UNCERTAIN or not (never_sent or inner == NONE) else NONE
        out = {k: v for k, v in error.items() if k not in ("retryable", "delivered_message_ids")}
        out["delivery"] = state
        if ids:
            out["delivered_message_ids"] = ids
        return {**out, "retryable": True} if state == NONE else out


def delivery_state(result: Any) -> str:
    """DELIVERED / PARTIAL / UNCERTAIN / NONE for a standalone sender's result dict. Senders that
    predate ``DeliveryOutcome`` are read by their envelope: success, an explicit ``retryable``
    (``send_error(nothing_sent=True)``: nothing sent), else a failure that may have landed."""
    if not isinstance(result, dict) or not result.get("error"):
        return DELIVERED
    if result.get("delivery") in (PARTIAL, UNCERTAIN, NONE):
        return result["delivery"]
    return NONE if result.get("retryable") is True else UNCERTAIN


def delivered_message_ids(result: Any) -> list[str]:
    """Ids a standalone send put in the chat (every landed chunk), ``[]`` when none are known."""
    ids = result.get("delivered_message_ids") if isinstance(result, dict) else None
    return [str(i) for i in ids or () if i is not None]


def config_connected_extra(*keys: str) -> Callable[[Any], bool]:
    """``PlatformEntry.config_connected_fn``: connected when the merged PlatformConfig carries a
    token/api_key or every ``extra`` key (no env fallback; that is ``is_connected``'s job)."""

    def config_connected(config: Any) -> bool:
        return bool(config.token or config.api_key) or all(config.extra.get(k) for k in keys)

    return config_connected


def coerce_port(value: Any, default: int) -> int:
    """``int(value)`` or ``default`` when unparseable (incl. non-finite YAML like ``.inf``)."""
    try:
        return int(value)
    except (TypeError, ValueError, OverflowError):
        return default


def loopback_peer_uid(client: tuple[str, int], server: tuple[str, int]) -> int | None:
    """Owner UID of the client end of a local TCP connection, from Linux ``/proc/net/tcp*``.

    Both ends of a loopback connection are listed with their socket owner; the client's is
    the row whose local address is *client* and remote address is *server*. None when absent
    (another network namespace, a closed connection, a record no process owns any more) or
    unreadable.
    """
    def _normal(host: str | bytes, port: int):
        address = ipaddress.ip_address(host)
        return getattr(address, "ipv4_mapped", None) or address, port

    def _row_address(field: str):
        host_hex, port_hex = field.split(":")
        raw = bytes.fromhex(host_hex)
        # The kernel prints each 32-bit word of the address in host byte order.
        packed = b"".join(int.from_bytes(raw[i:i + 4], "big").to_bytes(4, sys.byteorder)
                          for i in range(0, len(raw), 4))
        return _normal(packed, int(port_hex, 16))

    try:
        wanted = (_normal(*client), _normal(*server))
    except ValueError:
        return None
    for table in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            with open(table, encoding="ascii") as stream:
                rows = stream.read().splitlines()[1:]
        except OSError:
            continue
        for row in rows:
            fields = row.split()
            try:
                # Inode 0 is a record no process owns (TIME_WAIT, an orphaned FIN_WAIT2): the kernel
                # prints uid 0 for it, which must not read as a root-owned socket.
                if (_row_address(fields[1]), _row_address(fields[2])) == wanted and int(fields[9]) != 0:
                    return int(fields[7])
            except (IndexError, ValueError):
                continue
    return None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
