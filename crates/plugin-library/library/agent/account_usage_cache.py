# Copied from Hermes Agent v1.0.8, file agent/account_usage_cache.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What ``model.options`` knows about subscription usage without waiting on the network.

Usage windows come from a provider API (:func:`agent.account_usage.fetch_account_usage`), so a
picker reads this cache and asks for a background refresh instead of fetching inline. Every fetch
lands here, including the one ``session.usage`` runs after each turn, so a picker is at most one
turn or one refresh interval behind.

Slots are keyed per profile home AND per account: one process may serve many profiles, and a
provider may have a pool of credentials whose usage must not contaminate each other. A fetcher
that can identify its account (a decoded Codex JWT principal) dedupes several credentials of one
account onto a single slot; fetchers that cannot get one slot per credential, never a
provider-wide singleton. Single and pooled reads of a known login use the SAME account slot:
changing the pool size must not resurrect a previous reading. The provider slot remains for
providers without a discoverable credential (e.g. a self-managed plugin).
"""

from __future__ import annotations

from typing import Any


def _identity_id_for(provider: str, entry: Any) -> str:
    """Stable non-secret account id of one pool entry, for slot keys and wire ``accounts[].id``.

    A trusted decoded identity (Codex JWT principal) wins: several credentials of one account
    share a slot, so the account is counted once. Without one, the entry's token fingerprint
    stands in — same token ⇒ same account, and a replaced token never reuses the old quota.
    A metadata-only row (no token) falls back to the entry id: nothing better is knowable.
    """
    token = str(getattr(entry, "runtime_api_key", "") or "").strip()
    if not token:
        return f"entry:{getattr(entry, 'id', '')}"
    return _token_identity(provider, token)


def _token_identity(provider: str, token: str) -> str:
    if provider == "openai-codex":
        from agent.credential_pool import _codex_principal_identity

        principal = _codex_principal_identity(token)
        if principal:
            return f"codex:{principal[0]}:{principal[1]}"
    import hashlib

    return f"fp:{hashlib.sha256(token.encode('utf-8')).hexdigest()[:16]}"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
