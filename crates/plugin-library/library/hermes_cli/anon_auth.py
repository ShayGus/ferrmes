# Copied from Hermes Agent v1.0.8, file hermes_cli/anon_auth.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Nous free-tier identity: the ``anonymous`` auth method of the ``nous`` provider.

The identity is created in two places: by the desktop's first install, which claims the welcome
trial (``hermes_cli.welcome_trial``), and on the first hosted connector action for anyone without a
Nous identity (``tools.connectors.gateway.config.ensure_guest_identity``, gated by ``guest_allowed``).
Either mints an anonymous Nous account (``POST /api/anonymous/create``); its ``anon_`` credential is
later exchanged for short-lived JWTs (``POST /api/anonymous/token``). The result is persisted as the
singleton ``providers.nous``. Only a guest stamped with the trial claim carries inference
(:func:`free_inference_active`), on every surface of the install once the desktop claimed it: chats,
cron, side agents, workers, the CLI. Every other guest serves connectors and managed tools. In the resolver ladder (``resolve_provider``) a guest that
carries inference sits directly above the implicit AWS Bedrock chain (NS-829): any explicit provider
(env key, ``model.provider``, OpenRouter pool, a logged-in ``active_provider``) beats it, and the
ladder never creates one.

Only two mechanics differ from an OAuth login and both are isolated behind ``is_guest_state``:
token acquisition (re-exchange the ``anon_`` credential; there is no refresh token) and routing
(the welcome inference host, single model ``nous/welcome``).

Users are never shown the words guest / anonymous / account for this state: surfaces say
"Nous · free tier". Two user-facing verbs reach the same flow, both keeping the identity's
connectors: ``hermes auth upgrade`` in a terminal and ``/login`` inside a chat.

Lifecycle lives in ONE primitive, :func:`_reconcile_and_provision`: adopt what the shared store already
holds, else mint under the shared-store lock. :func:`ensure_portal_identity` (connectors) and the
welcome-trial claim are its only callers; nothing else calls :func:`mint_guest`.
"""

from __future__ import annotations

from typing import Any, Optional

ANON_AUTH_METHOD = "anonymous"


def is_guest_state(state: Any) -> bool:
    return isinstance(state, dict) and state.get("auth_method") == ANON_AUTH_METHOD


# Fairshare refusal reasons the welcome tier can answer with (api ``FairshareRefusalReason``).
WELCOME_REFUSAL_REASONS = frozenset(
    {"model_not_free", "feature_not_free", "at_capacity", "admission_closed", "rate_limited",
     "free_trial_used"})


def parse_welcome_refusal(body: Any) -> Optional[dict[str, Any]]:
    """The structured welcome-tier refusal in a gateway 429 body, or None for any other shape.

    Returns ``{"reason", "retry_after", "alternates", "upgrade_url"}`` with ``retry_after`` an int
    of whole seconds (0 when the gateway sent none) and ``alternates`` a list of model ids.
    """
    if not isinstance(body, dict):
        return None
    reason = body.get("reason")
    if not isinstance(reason, str) or reason not in WELCOME_REFUSAL_REASONS:
        return None
    raw_retry = body.get("retry_after")
    try:
        retry_after = max(0, int(float(raw_retry))) if raw_retry not in (None, "") else 0
    except (TypeError, ValueError):
        retry_after = 0
    raw_alternates = body.get("alternates")
    alternates = [str(a) for a in raw_alternates if isinstance(a, str) and a] if isinstance(raw_alternates, list) else []
    upgrade_url = body.get("upgrade_url")
    return {"reason": reason, "retry_after": retry_after, "alternates": alternates,
            "upgrade_url": upgrade_url if isinstance(upgrade_url, str) else ""}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
