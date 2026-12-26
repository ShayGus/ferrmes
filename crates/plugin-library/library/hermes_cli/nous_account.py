# Copied from Hermes Agent v1.0.8, file hermes_cli/nous_account.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Normalized Nous Portal account entitlement helpers."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from typing import Any, Literal, Optional
from hermes_cli.nous_billing import BillingLookupFailure

NousAccountInfoSource = Literal["jwt", "account_api", "inference_key", "none", "error"]


@dataclass(frozen=True)
class NousPortalSubscriptionInfo:
    plan: Optional[str] = None
    tier: Optional[int] = None
    monthly_charge: Optional[float] = None
    monthly_credits: Optional[float] = None
    current_period_end: Optional[str] = None
    credits_remaining: Optional[float] = None
    rollover_credits: Optional[float] = None


@dataclass(frozen=True)
class NousPaidServiceAccessInfo:
    allowed: Optional[bool] = None
    paid_access: Optional[bool] = None
    reason: Optional[str] = None
    organisation_id: Optional[str] = None
    effective_at_ms: Optional[int] = None
    has_active_subscription: Optional[bool] = None
    active_subscription_is_paid: Optional[bool] = None
    subscription_tier: Optional[int] = None
    subscription_monthly_charge: Optional[float] = None
    subscription_credits_remaining: Optional[float] = None
    purchased_credits_remaining: Optional[float] = None
    total_usable_credits: Optional[float] = None
    member_spend_cap_exceeded: Optional[bool] = None
    member_spend_cap_usd: Optional[float] = None
    member_spend_usd: Optional[float] = None
    member_spend_cap_remaining_usd: Optional[float] = None


@dataclass(frozen=True)
class NousUsageWindowInfo:
    """Portal ``usage_window`` block: a usage-window plan's allowances (``gauges``, the server's list in
    display order; see agent/usage_gauges.py), auto top-up, a paused reason while the plan's renewal is
    unpaid, and the plan's picks. Absent from the account body for every other account."""

    # The server's allowance list (agent.usage_gauges.WindowGauge). None when the portal sends none.
    gauges: Optional[tuple[Any, ...]] = None
    # The plan's recommended picks, in order: pickers list them first, and they are the
    # models a limit line suggests. Every model is usable on the plan.
    featured_model_ids: Optional[tuple[str, ...]] = None
    auto_top_up_enabled: Optional[bool] = None
    paused_reason: Optional[str] = None
    # The account's "Keep going on credits" setting; None from a portal
    # that predates it (top-up is spent then, as before).
    keep_going_on_credits: Optional[bool] = None


@dataclass(frozen=True)
class NousToolAccessInfo:
    """Free tool-pool entitlement (Portal ``tool_access``), decoupled from paid/billing access.

    ``enabled``: a positive pool balance is live and not gated off; ``coverage``: tool category ->
    whether the pool funds it (FAL video is excluded).
    """

    enabled: bool = False
    coverage: dict[str, bool] = field(default_factory=dict)


_ANON_ACCOUNT_TIER = "anonymous"


def _normalize_tier(value: object) -> str:
    """Tier claims arrive verbatim from the JWT claim or the account payload, neither of which
    strips or casefolds. Compare them normalized so casing or padding can never turn the
    anonymous tier into a registered one."""
    return value.strip().lower() if isinstance(value, str) else ""


@dataclass(frozen=True)
class NousPortalAccountInfo:
    logged_in: bool
    source: NousAccountInfoSource
    fresh: bool
    user_id: Optional[str] = None
    org_id: Optional[str] = None
    org_slug: Optional[str] = None
    org_name: Optional[str] = None
    client_id: Optional[str] = None
    product_id: Optional[str] = None
    nous_client: Optional[str] = None
    portal_base_url: Optional[str] = None
    inference_base_url: Optional[str] = None
    inference_credential_present: bool = False
    credential_source: Optional[str] = None
    expires_at: Optional[datetime] = None
    email: Optional[str] = None
    privy_did: Optional[str] = None
    subscription: Optional[NousPortalSubscriptionInfo] = None
    paid_service_access: Optional[bool] = None
    paid_service_access_info: Optional[NousPaidServiceAccessInfo] = None
    tool_access: Optional[NousToolAccessInfo] = None
    # Portal ``usage_window`` (account API only): None for every account not on a usage-window plan.
    usage_window: Optional[NousUsageWindowInfo] = None
    raw_claims: Optional[dict[str, Any]] = None
    raw_account: Optional[dict[str, Any]] = None
    error: Optional[str] = None
    # Set with ``source="error"``: whether the failed lookup was a refused credential or an outage.
    failure: Optional[BillingLookupFailure] = None
    # NAS account tier claim; ``"anonymous"`` is the free tier (no Nous account behind it).
    account_tier: Optional[str] = None
    # Portal ``managed_tools`` (JWT claim and account API): the portal has enabled connectors for
    # this account. ``None`` = the portal did not say (a token minted before the claim shipped).
    managed_tools: Optional[bool] = None

    @property
    def is_paid(self) -> bool:
        return self.paid_service_access is True

    @property
    def is_anonymous_tier(self) -> bool:
        """The free tier: no Nous account, so no billing, credits, or entitlement to speak of.
        Compared case- and whitespace-insensitively — the claim is wire data."""
        return _normalize_tier(self.account_tier) == _ANON_ACCOUNT_TIER

    @property
    def is_free_tier(self) -> bool:
        return self.paid_service_access is False

    @property
    def tool_gateway_entitled(self) -> bool:
        """Paid access OR a live free tool pool; use ``tool_gateway_entitled_for`` per category."""
        return self.paid_service_access is True or bool(self.tool_access and self.tool_access.enabled)

    def tool_gateway_entitled_for(self, category: str) -> bool:
        """Paid users are entitled everywhere; pool users only where ``coverage[category]`` is true."""
        ta = self.tool_access
        return self.paid_service_access is True or bool(ta and ta.enabled and ta.coverage.get(category) is True)

    @property
    def managed_tools_rolled_out(self) -> bool:
        """Only a literal ``true`` from the portal counts; absent and unknown both read as out."""
        return self.managed_tools is True


def nous_portal_billing_url(account_info: Optional[NousPortalAccountInfo] = None) -> str:
    """Return the billing URL for a normalized Nous account snapshot."""
    try:
        from hermes_cli.auth import DEFAULT_NOUS_PORTAL_URL
    except Exception:
        DEFAULT_NOUS_PORTAL_URL = "https://portal.nousresearch.com"

    base = account_info.portal_base_url if account_info is not None else None
    if not _nonblank(base):
        base = DEFAULT_NOUS_PORTAL_URL
    return f"{base.rstrip('/')}/billing"


def nous_portal_topup_url(account_info: Optional[NousPortalAccountInfo] = None) -> str:
    """Portal top-up URL (``?topup=open`` auto-opens the top-up modal).

    Prefers the org-pinned ``{base}/orgs/{slug}/billing`` (skips the legacy shim's multi-org
    re-resolution); falls back to ``{base}/billing`` when ``org_slug`` is null — never
    ``/orgs/None/billing``.
    """
    base = nous_portal_billing_url(account_info)[: -len("/billing")]
    slug = getattr(account_info, "org_slug", None) if account_info is not None else None
    if _nonblank(slug):
        from urllib.parse import quote

        return f"{base}/orgs/{quote(slug.strip(), safe='')}/billing?topup=open"
    return f"{base}/billing?topup=open"


def _nonblank(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
