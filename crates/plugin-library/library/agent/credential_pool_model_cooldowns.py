# Copied from Hermes Agent v1.0.8, file agent/credential_pool_model_cooldowns.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Model-scoped rate-limit cooldowns for pooled credentials.

Anthropic enforces its API rate limits (requests / tokens per minute) per
model, so a generic 429 for one Claude model says nothing about the same
credential's standing for its sibling models. Such a 429 is recorded as a
cooldown on the requested model only, beside the credential-wide status that
auth, billing and payment failures keep benching the whole credential with.

A Claude subscription 429 that names a spent account-wide plan window is the
exception: every model on that account is refused until the window resets, so
the credential is benched as a whole (#149112).
"""

from __future__ import annotations

import time
from typing import Any, Optional
from agent.credential_pool_errors import COOLDOWN_KIND_ENTITLEMENT, COOLDOWN_KINDS
from agent.credential_pool_timestamps import _parse_absolute_timestamp

# Claude subscription plan windows. A plan 429 carries ``anthropic-ratelimit-unified-status: rejected``
# and names the refusing window in ``anthropic-ratelimit-unified-representative-claim``. ``five_hour``
# and ``seven_day`` cap the whole account; a family claim (``seven_day_opus``) caps one model family.
ACCOUNT_WIDE_PLAN_WINDOWS = frozenset({"five_hour", "seven_day"})


def record_plan_window(context: dict[str, Any], headers: Any) -> None:
    """Record the Claude plan window a rejected response names as ``subscription_window``, and the
    window's ``anthropic-ratelimit-unified-reset`` as ``reset_at`` when nothing earlier set one. For an
    account-wide window a future unified reset is authoritative and replaces any earlier value
    (``retry-after`` times the next request, not the window)."""
    if str(headers.get("anthropic-ratelimit-unified-status") or "").strip().lower() != "rejected":
        return
    claim = str(headers.get("anthropic-ratelimit-unified-representative-claim") or "").strip().lower()
    if claim:
        context["subscription_window"] = claim
    reset_at = _parse_absolute_timestamp(headers.get("anthropic-ratelimit-unified-reset"))
    if reset_at is not None and (
            "reset_at" not in context or (claim in ACCOUNT_WIDE_PLAN_WINDOWS and reset_at > time.time())):
        context["reset_at"] = reset_at


MODEL_USAGE_WINDOW_CAP_SECONDS = 32 * 24 * 60 * 60


def is_entitlement_bench(entry: PooledCredential, model: str, until: float, now: float) -> bool:
    """Whether *entry*'s cooldown for *model* says the plan lacks the model, not that a window is cooling.

    The kind recorded beside the cooldown answers (``model_cooldown_kinds``): the time left shrinks, so a
    year-long bench would read as a window in its last month. A kindless row (written before kinds were
    recorded) falls back to that reading: further out than any rate window resets.
    """
    kind = (entry.model_cooldown_kinds or {}).get(model)
    if kind in COOLDOWN_KINDS:
        return kind == COOLDOWN_KIND_ENTITLEMENT
    return until - now > MODEL_USAGE_WINDOW_CAP_SECONDS


def model_cooldown_until(entry: PooledCredential, model: Optional[str]) -> Optional[float]:
    """Active cooldown blocking *entry* for *model*, or ``None``.

    Callers that do not know the model stay conservative about rate windows: any
    active one blocks them, so an unscoped route cannot reuse a throttled credential.
    An entitlement bench never blocks them: it says the plan lacks one model, not
    that the login is cooling, and a model-less caller benched for a year reads a
    healthy login as gone (#156377).
    """
    cooldowns = entry.model_cooldowns or {}
    now = time.time()
    values = (cooldowns.get(model),) if model else [
        until for scoped, until in cooldowns.items()
        if isinstance(until, (int, float)) and not is_entitlement_bench(entry, scoped, until, now)]
    active = [float(until) for until in values if isinstance(until, (int, float)) and until > now]
    return max(active) if active else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
