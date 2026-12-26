# Copied from Hermes Agent v1.0.8, file providers/base.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Provider profile base class.

A ProviderProfile declares everything about an inference provider in one place:
auth, endpoints, client quirks, request-time quirks. The transport reads this
instead of receiving 20+ boolean flags.

Provider profiles are DECLARATIVE — they describe the provider's behavior.
They do NOT own client construction, credential rotation, or streaming.
Those stay on AIAgent.
"""

from __future__ import annotations

import logging
import threading
from typing import Any, Callable, Mapping, Protocol, Required, TypedDict

logger = logging.getLogger(__name__)
# Sentinel for "omit temperature entirely" (Kimi: server manages it)
OMIT_TEMPERATURE = object()


class PKCESession(Protocol):
    """In-flight browser PKCE sign-in returned by ``ProviderProfile.start_pkce_login``.

    The session only exchanges the authorization code; it never saves credentials.
    """

    auth_url: str  # authorize URL the UI opens
    expires_in: int  # seconds before the session lapses (optional attribute; core defaults to 600)
    poll_interval: int  # UI poll cadence in seconds (optional attribute; core defaults to 2)

    def wait_for_callback(self, *, cancelled: Callable[[], bool] | None = None) -> Mapping[str, Any] | None:
        """Block until the loopback redirect arrives and return the token fields; ``None`` once
        *cancelled* returns True or the session was closed/completed elsewhere; raise on timeout."""

    def submit_code(self, raw_code_or_url: str) -> Mapping[str, Any]:
        """Exchange a pasted callback URL (``?code=...&state=...``) or bare code for token fields."""

    def close(self) -> None:
        """Release the loopback listener; idempotent."""


class PKCEStartResult(TypedDict, total=False):
    """Preferred ``start_pkce_login()`` return value.

    ``on_complete(tokens) -> Mapping | None`` is the ONLY place credentials are saved: core calls it
    once with the token fields inside the session's profile scope (and skips it when the session was
    cancelled first); its optional ``account_email``/``email`` is shown in the UI. A bare
    :class:`PKCESession` is still accepted, but then core saves nothing and only marks the provider active.
    """

    session: Required[PKCESession]
    on_complete: Callable[[Mapping[str, Any]], Mapping[str, Any] | None]


class AccountUsagePolicy(TypedDict, total=False):
    """Optional ``account_usage_policy()`` return value: how surfaces fetch and show account usage.

    Every field is optional and normalized defensively (``agent.account_usage.account_usage_policy``):
    an unknown or malformed value falls back to its default and never raises. A plugin returns a
    plain ``dict``, so it never needs to import this class.

    ``fetch_mode``: ``"background"`` (default; catalog reads refresh the cache) or ``"on_demand"``
    (only an explicit picker/``/usage``/``/status`` read fetches; catalog reads never poll).
    ``display_mode``: ``"low_only"`` (default; a chip only when nearly spent) or ``"persistent"``
    (one pooled allowance, always shown). ``show_in_status``: include the usage block in
    ``/status`` (default False). These three are orthogonal and honored for any declared policy.

    Persistent display only (a ``low_only`` chip ignores them and its rows never carry them):
    ``precision``: decimal places, 0 or 1 (default 1). ``warn_used_percent``/``danger_used_percent``:
    threshold colors (defaults 80/95). ``show_unavailable``: say ``Usage temporarily unavailable``
    instead of hiding a failed read (default True). ``summary_label``: heading of the pooled
    allowance in ``/usage`` and ``/status`` (fallback: the snapshot title).
    """

    fetch_mode: str
    display_mode: str
    precision: int
    warn_used_percent: float
    danger_used_percent: float
    show_in_status: bool
    show_unavailable: bool
    summary_label: str


_RESOLVE_LOCK = threading.RLock()  # re-entrant: a callback may read another LazyHeaders


class LazyHeaders(dict[str, str]):
    """``default_headers`` whose callable values (a User-Agent carrying the release) run on first read.

    A source checkout resolves the release from git, and every CLI start imports all provider plugins
    (``hermes_cli.config`` lists their env vars), so headers built at import made every command pay git
    subprocesses for a request it may never send. Keys are stored up front, so ``in``/``len`` stay lazy,
    and the class stays a real ``dict``: plugins copy, merge, mutate and serialize ``default_headers``.

    Every method that reads or writes a value resolves first; ``__iter__`` is overridden so CPython's
    ``dict(x)``/``{**x}``/``f(**x)`` merge leaves its raw-storage fast path for ``keys()`` +
    ``__getitem__``, and ``json.dumps`` takes ``items()`` because the stored keys make the dict
    non-empty. Copies (``.copy()``, ``|``, ``copy``/``pickle``) are plain resolved dicts.
    """

    __slots__ = ("_pending",)

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        super().__init__(*args, **kwargs)
        self._pending = any(callable(value) for value in dict.values(self))

    def _resolved(self) -> LazyHeaders:
        if self._pending:
            # One resolver: concurrent first reads (parallel aux clients) would each walk git.
            with _RESOLVE_LOCK:
                if self._pending:
                    for key, value in list(dict.items(self)):
                        if callable(value):
                            dict.__setitem__(self, key, value())
                    self._pending = False
        return self

    def __getitem__(self, key: str) -> str:
        return dict.__getitem__(self._resolved(), key)

    def __iter__(self):
        return dict.__iter__(self._resolved())

    def __reversed__(self):
        return dict.__reversed__(self._resolved())

    def __repr__(self) -> str:
        return dict.__repr__(self._resolved())

    def __eq__(self, other: object) -> bool:
        return dict.__eq__(self._resolved(), other._resolved() if isinstance(other, LazyHeaders) else other)

    def __ne__(self, other: object) -> bool:
        equal = self.__eq__(other)
        return equal if equal is NotImplemented else not equal

    def __or__(self, other: Any) -> Any:
        return dict.__or__(self._resolved(), other)

    def __ror__(self, other: Any) -> Any:
        return dict.__or__(other, self._resolved()) if isinstance(other, dict) else NotImplemented

    def __ior__(self, other: Any) -> LazyHeaders:
        return dict.__ior__(self._resolved(), other)

    def __reduce__(self) -> tuple:
        return (dict, (dict.copy(self._resolved()),))

    def get(self, key: str, default: Any = None) -> Any:
        return dict.get(self._resolved(), key, default)

    def keys(self):
        return dict.keys(self._resolved())

    def values(self):
        return dict.values(self._resolved())

    def items(self):
        return dict.items(self._resolved())

    def copy(self) -> dict[str, str]:
        return dict.copy(self._resolved())

    def __setitem__(self, key: str, value: str) -> None:
        dict.__setitem__(self._resolved(), key, value)

    def __delitem__(self, key: str) -> None:
        dict.__delitem__(self._resolved(), key)

    def pop(self, *args: Any) -> Any:
        return dict.pop(self._resolved(), *args)

    def popitem(self) -> tuple[str, str]:
        return dict.popitem(self._resolved())

    def setdefault(self, key: str, default: Any = None) -> Any:
        return dict.setdefault(self._resolved(), key, default)

    def update(self, *args: Any, **kwargs: Any) -> None:
        dict.update(self._resolved(), *args, **kwargs)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
