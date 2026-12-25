# Copied from Hermes Agent v1.0.8, file hermes_cli/nous_billing.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Nous Portal Remote Spending HTTP client.

Thin, fail-loud client for the ``/api/billing/*`` endpoints the terminal billing screens drive.
``nous_account.py`` owns read-only entitlement/balance; this module owns the *write* side: buy
credits, poll a charge, configure auto-reload, change plan. Money is decimal, never float: the
server emits decimal STRINGS (``"142.5"``), parsed with :class:`decimal.Decimal` by callers.
"""

from __future__ import annotations

from enum import Enum


class BillingLookupFailure(str, Enum):
    """Why a read-only billing/account lookup failed, decided once where the failure is caught."""

    AUTH_REJECTED = "auth_rejected"  # the credential was refused or is missing → sign in again
    RETRYABLE = "retryable"  # outage, timeout, transport, or a refresh the server asked to retry

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
