# Copied from Hermes Agent v1.0.8, file agent/account_usage.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
from __future__ import annotations

import logging
import math
from collections.abc import Mapping
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import Any, Optional
import httpx
from agent.retry_utils import parse_retry_after_seconds
from hermes_cli.auth import AuthError
from hermes_time import safe_strftime

logger = logging.getLogger(__name__)


def _utc_now() -> datetime:
    return datetime.now(UTC)


class AccountUsageRateLimited(Exception):
    """A usage endpoint answered 429: do not re-poll before ``reset_at``.

    Raised by a fetcher (today: Anthropic ``/api/oauth/usage``) and turned into an
    honest unavailable snapshot by :func:`fetch_account_usage` — the provider is
    rate-limited, not missing a credential. ``retry_after_s`` is the parsed
    ``retry-after`` value (delta-seconds, or an HTTP-date converted to a delay);
    ``reset_at`` is the wall-clock time the limit lifts.
    """

    def __init__(self, retry_after_s: float) -> None:
        now = _utc_now()
        try:
            seconds = float(retry_after_s)
            self.retry_after_s = max(0.0, seconds) if math.isfinite(seconds) else DEFAULT_RATE_LIMIT_S
            self.reset_at = now + timedelta(seconds=self.retry_after_s)
        except (OverflowError, ValueError):
            # An infinite or unrepresentable header must not abort the rest of a pool refresh.
            self.retry_after_s = DEFAULT_RATE_LIMIT_S
            self.reset_at = now + timedelta(seconds=self.retry_after_s)
        super().__init__(
            f"usage endpoint rate-limited; retry after {self.retry_after_s:g}s"
        )


# No ``retry-after`` header (or an unparseable one): fall back to the picker's normal
# refresh interval instead of hammering the endpoint on every picker open.
DEFAULT_RATE_LIMIT_S = 120.0


@dataclass(frozen=True)
class AccountUsageWindow:
    label: str
    used_percent: Optional[float] = None
    reset_at: Optional[datetime] = None
    detail: Optional[str] = None
    # ``account``: exhausting this window exhausts the whole login (Codex session/weekly).
    # ``model``: the window caps only one model family (Anthropic Opus/Sonnet weekly) and can
    # never imply the account itself is out of quota.
    scope: str = "account"


@dataclass(frozen=True)
class AccountUsageSnapshot:
    provider: str
    source: str
    fetched_at: datetime
    title: str = "Account limits"
    plan: Optional[str] = None
    windows: tuple[AccountUsageWindow, ...] = ()
    details: tuple[str, ...] = ()
    unavailable_reason: Optional[str] = None
    # Stable account identity of the credential the snapshot was fetched with (e.g. a decoded
    # Codex JWT principal), when the provider supports one. Never a secret; ``None`` = the
    # fetcher cannot tell accounts apart, so the snapshot belongs to the provider's legacy slot.
    identity: Optional[str] = None
    # Exact decoded provider response body (no headers/credentials) for integrations that need
    # fields Hermes does not normalize yet. Only populated by providers that fetch a JSON body.
    raw: Optional[dict] = None
    # Usage-window plans only: the stacked bar layout. Every other snapshot
    # renders exactly as before.
    usage_window: bool = False
    # Each model's share of the usage so far (persistent pooled allowances): proportions of one
    # allowance, never per-model windows or caps.
    model_shares: tuple[tuple[str, float], ...] = ()

    @property
    def available(self) -> bool:
        return bool(self.windows or self.details) and not self.unavailable_reason


def _snapshot(provider: str, source: str, windows: list, details: list, **kw: Any) -> AccountUsageSnapshot:
    return AccountUsageSnapshot(provider=provider, source=source, fetched_at=_utc_now(), windows=tuple(windows), details=tuple(details), **kw)


def _parse_dt(value: Any) -> Optional[datetime]:
    if value in {None, ""}:
        return None
    if isinstance(value, (int, float)):
        return datetime.fromtimestamp(float(value), tz=UTC)
    if not isinstance(value, str) or not (text := value.strip()):
        return None
    text = text[:-1] + "+00:00" if text.endswith("Z") else text
    try:
        dt = datetime.fromisoformat(text)
        return dt if dt.tzinfo else dt.replace(tzinfo=UTC)
    except ValueError:
        return None


_POLICY_FETCH_MODES = ("background", "on_demand")
_POLICY_DISPLAY_MODES = ("low_only", "persistent")
UNAVAILABLE_USAGE_TEXT = "Usage temporarily unavailable"


def _policy_percent(value: Any, default: float) -> float:
    # Range check before any float conversion: an out-of-range int (10**400) would overflow it.
    if type(value) not in (int, float) or not 0 <= value <= 100 or not math.isfinite(value):
        return default
    return float(value)


def normalize_account_usage_policy(raw: Any) -> dict[str, Any]:
    """``ProviderProfile.account_usage_policy()`` with every field present and valid. Unknown keys,
    wrong types and out-of-range values fall back to defaults; nothing here raises."""
    raw = raw if isinstance(raw, Mapping) else {}

    def pick(key: str, allowed: tuple, default: Any) -> Any:
        value = raw.get(key)
        return value if isinstance(value, str) and value in allowed else default

    display = pick("display_mode", _POLICY_DISPLAY_MODES, "low_only")
    persistent = display == "persistent"
    precision = raw.get("precision")
    warn = _policy_percent(raw.get("warn_used_percent"), 80.0)
    danger = _policy_percent(raw.get("danger_used_percent"), 95.0)
    if danger < warn:
        warn, danger = 80.0, 95.0
    label = raw.get("summary_label")
    label = label.strip()[:120] if isinstance(label, str) and label.strip() else None
    return {
        "fetch_mode": pick("fetch_mode", _POLICY_FETCH_MODES, "background"),
        "display_mode": display,
        "precision": precision if type(precision) is int and precision in (0, 1) else (1 if persistent else 0),
        "warn_used_percent": warn,
        "danger_used_percent": danger,
        "show_in_status": raw.get("show_in_status") is True,
        "show_unavailable": raw.get("show_unavailable") if type(raw.get("show_unavailable")) is bool else persistent,
        "summary_label": label,
    }


def valid_model_shares(snapshot: Optional[AccountUsageSnapshot]) -> list[tuple[str, float]]:
    """*snapshot*'s model shares that are real percentages (0 < share <= 100), in order. The range
    check runs before ``math.isfinite`` so an out-of-range int (10**400) never overflows a float."""
    return [(str(model), float(share)) for model, share in getattr(snapshot, "model_shares", None) or ()
            if type(share) in (int, float) and 0 < share <= 100 and math.isfinite(share)]


def _codex_backend_urls(base_url: str) -> tuple[str, str, str]:
    """Codex backend endpoints (usage, reset-credits list, consume). Mirrors the Codex CLI's PathStyle
    split: ``/backend-api`` bases use the ChatGPT ``/wham/`` paths; everything else ``/api/codex/``."""
    normalized = (base_url or "").strip().rstrip("/") or "https://chatgpt.com/backend-api/codex"
    normalized = normalized.removesuffix("/codex")
    prefix = normalized + ("/wham" if "/backend-api" in normalized else "/api/codex")
    return (prefix + "/usage", prefix + "/rate-limit-reset-credits", prefix + "/rate-limit-reset-credits/consume")


class NoCodexUsageCredential(RuntimeError):
    """No Codex credential anywhere: the usage fetcher's "nothing to report", not a failed fetch."""


class UsageCredentialUnavailable(RuntimeError):
    """Credentials are configured but none can be used now (quota cooldown, disabled): a failed fetch
    whose cause is this fixed text, never "no credential"."""

    def __init__(self) -> None:
        super().__init__("every configured credential is cooling down or disabled")


def _usage_windows(
    source: dict, mapping: tuple[tuple[str, str], ...], used_key: str, reset_key: str, *, fraction: bool = False,
    model_scoped: frozenset[str] | set[str] = frozenset(),
) -> list[AccountUsageWindow]:
    """Build windows from ``source[key][used_key]``; ``fraction`` scales values <= 1 to percent.
    ``model_scoped`` keys build windows that cap only a model family, never the account."""
    windows: list[AccountUsageWindow] = []
    for key, label in mapping:
        window = source.get(key) or {}
        used = window.get(used_key)
        if used is None:
            continue
        used = float(used)
        if fraction and used <= 1:
            used *= 100
        windows.append(AccountUsageWindow(
            label=label, used_percent=used, reset_at=_parse_dt(window.get(reset_key)),
            scope="model" if key in model_scoped else "account",
        ))
    return windows


def _codex_snapshot_identity(token: str) -> Optional[str]:
    """Trusted per-account identity of a Codex credential: the decoded JWT principal
    (``chatgpt_account_id`` + ``sub``), never the token itself. Two credentials for one
    workspace member share it, so pool accounts are counted once, honestly."""
    from agent.credential_pool import _codex_principal_identity

    principal = _codex_principal_identity(token)
    return f"codex:{principal[0]}:{principal[1]}" if principal else None


@dataclass(frozen=True)
class CodexResetRedeemResult:
    """Outcome of a `/usage reset` attempt against the Codex backend."""

    status: str  # reset|nothing_to_reset|no_credit|already_redeemed|not_exhausted|no_credits_banked|unavailable
    message: str
    available_count: int = 0
    windows_reset: int = 0

    @property
    def redeemed(self) -> bool:
        return self.status == "reset"


# Wall-clock bound on a plugin profile's ``fetch_account_usage`` hook. The built-in fetchers above carry
# their own httpx timeouts; a plugin hook is arbitrary code, and the gateway/TUI ``/usage`` paths await
# this function with no deadline of their own (only the CLI wraps it in a 10 s future), so the bound
# lives here where every surface shares it.
PLUGIN_USAGE_HOOK_DEADLINE_S = 10.0


def describe_fetch_error(exc: BaseException) -> str:
    """Short, non-secret cause of a failed usage fetch.

    Only structured fields Hermes controls are spelled out: an HTTP status (with the standard
    reason phrase) and the fixed text of ``UsageCredentialUnavailable``. Every other exception —
    a transport error (``ConnectError``, ``ReadTimeout``), a plugin hook's, an ``OSError`` —
    contributes only its class name: its message is free text a transport or plugin chose, and an
    opaque credential in it is something no redaction pattern can recognize."""
    name = type(exc).__name__
    if isinstance(exc, httpx.HTTPStatusError):
        # The standard phrase, not the server's status line: a remote party controls that text.
        code = exc.response.status_code
        return f"{name}: HTTP {code} {httpx.codes.get_reason_phrase(code)}".rstrip()
    if isinstance(exc, UsageCredentialUnavailable):
        return str(exc)
    return name


from agent.usage_gauges import BP_FULL
from agent.account_usage_nous import CreditsView, apply_header_gauge, build_nous_credits_snapshot

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
