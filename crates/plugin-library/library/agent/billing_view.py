# Copied from Hermes Agent v1.0.8, file agent/billing_view.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Surface-agnostic core for the Remote Spending screens (CLI ``_show_billing``, TUI JSON-RPC).

One fetch/parse per concern; the server payload is parsed into frozen dataclasses.
**Fail open**: when not logged in or the portal is unreachable, return a struct with
``logged_in=False`` and let the surface degrade gracefully (never crash).

Money discipline: the server emits decimal STRINGS (``"142.5"``, not fixed 2dp).
We keep them as :class:`decimal.Decimal` end-to-end and only format for display.
"""

from __future__ import annotations

from dataclasses import dataclass
from decimal import Decimal
from typing import Optional

# resolvedVia (server card-on-file ladder rung) → "why THIS card?". Unknown/absent
# rungs render no label so older servers degrade cleanly.
_CARD_PROVENANCE_LABELS = {
    "subPin": "the card on your subscription",
    "customerDefault": "your default card saved on the portal",
    "autoRefill": "your auto-reload card",
}


@dataclass(frozen=True)
class CardInfo:
    brand: str
    last4: str
    resolved_via: Optional[str] = None  # ladder rung; None on pre-resolver payloads

    @property
    def masked(self) -> str:
        # A Link payment method has no card number (last4 = "") — brand alone, not "Link ····".
        return f"{self.brand} ····{self.last4}" if self.last4 else self.brand

    @property
    def provenance(self) -> Optional[str]:
        """Human label for why this card was picked, or None (unknown rung / old server)."""
        return _CARD_PROVENANCE_LABELS.get(self.resolved_via) if self.resolved_via is not None else None

    @property
    def display(self) -> str:
        """``Visa ····4242 — the card on your subscription`` (masked only when provenance unknown)."""
        label = self.provenance
        return f"{self.masked} — {label}" if label else self.masked


@dataclass(frozen=True)
class PaymentMethodInfo:
    """Payment method on file. ``kind`` is "card" | "link" | "unknown" (settled at parse time
    so consumers only see fields that belong to the kind they are looking at)."""

    kind: str
    brand: Optional[str] = None
    last4: Optional[str] = None
    wallet: Optional[str] = None
    email: Optional[str] = None
    resolved_via: Optional[str] = None
    raw_kind: Optional[str] = None  # what the server called an unrecognised kind


@dataclass(frozen=True)
class MonthlyCap:
    limit_usd: Optional[Decimal] = None
    spent_this_month_usd: Optional[Decimal] = None
    is_default_ceiling: bool = False


@dataclass(frozen=True)
class AutoReloadCard:
    kind: str  # "canonical" | "distinct" | "none"
    payment_method_id: Optional[str] = None
    brand: Optional[str] = None
    last4: Optional[str] = None


@dataclass(frozen=True)
class AutoReload:
    enabled: bool = False
    threshold_usd: Optional[Decimal] = None
    reload_to_usd: Optional[Decimal] = None
    card: Optional[AutoReloadCard] = None


class OrgRoleCapability:
    """``is_admin`` / ``can_change_plan`` shared by the billing and subscription states."""

    role: Optional[str]
    can_change_plan_raw: Optional[bool]

    @property
    def is_admin(self) -> bool:
        """Display only — legacy OWNER/ADMIN check; gate plan-change actions on :attr:`can_change_plan`."""
        return (self.role or "").upper() in ("OWNER", "ADMIN")

    @property
    def can_change_plan(self) -> bool:
        """Server capability when supplied; otherwise the legacy role fallback."""
        return self.can_change_plan_raw if self.can_change_plan_raw is not None else self.is_admin


@dataclass(frozen=True)
class BillingState(OrgRoleCapability):
    """Parsed ``GET /api/billing/state``; fail-open ``logged_in=False`` (empty fields) when unavailable."""

    logged_in: bool
    org_id: Optional[str] = None
    org_slug: Optional[str] = None
    org_name: Optional[str] = None
    role: Optional[str] = None  # "OWNER" | "ADMIN" | "FINANCE_ADMIN" | "SECURITY_ADMIN" | "MEMBER"
    can_change_plan_raw: Optional[bool] = None
    balance_usd: Optional[Decimal] = None
    cli_billing_enabled: bool = False
    charge_presets: tuple[Decimal, ...] = ()
    min_usd: Optional[Decimal] = None
    max_usd: Optional[Decimal] = None
    card: Optional[CardInfo] = None
    payment_method: Optional[PaymentMethodInfo] = None
    monthly_cap: Optional[MonthlyCap] = None
    auto_reload: Optional[AutoReload] = None
    # Window plans only: "Keep going on credits". None below ADMIN, on any
    # other plan, and from a portal that predates the setting (no control offered).
    keep_going_on_credits: Optional[bool] = None
    portal_url: Optional[str] = None
    error: Optional[str] = None  # set when the fetch failed (vs cleanly not-logged-in)
    failure: Optional[BillingLookupFailure] = None  # set on any failed fetch: credential refused vs outage

    @property
    def can_charge(self) -> bool:
        """Offer charge/auto-reload actions: ``can_change_plan`` (server-grantable, e.g. FINANCE_ADMIN)
        AND the per-org kill-switch. Display gating only — the server still enforces."""
        return self.can_change_plan and self.cli_billing_enabled

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
