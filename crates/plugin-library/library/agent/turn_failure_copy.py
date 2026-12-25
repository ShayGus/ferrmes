# Copied from Hermes Agent v1.0.8, file agent/turn_failure_copy.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""User-facing copy and ``failure_reason`` stamping for terminal failed-turn results.

Every terminal result dict the turn loop returns must carry ``failure_reason`` (a
``FailoverReason`` value or one of :data:`SITE_FAILURE_CODES`) and ``failure_retryable`` so
``agent/error_surface.py`` yields a specific descriptor instead of ``unknown``. The copy
tables here say WHAT happened and WHAT TO DO in plain words; raw provider detail rides a
trailing "Provider said:" / "Details:" line.
"""

from __future__ import annotations

from typing import Any, Optional
from agent.error_classifier import FailoverReason
from session_rules.turns import FAILED_TURN_DISPLAY_KIND, PARTIAL_FAILED_TURN_NOTICE

FAILED_TURN_NOTICE = (
    "Your request was not processed. Send it again if you still want me to carry it out."
)
# A turn no person sent (a cron run, a process completion, a webhook delivery) lost across a gateway
# restart, or fenced inside the running owner (a lost managed worker): it settles interrupted and is
# never re-run, so nobody is asked to resend it (#134889 GW-10). Neutral: not every path restarted.
AUTOMATION_INTERRUPTED_NOTICE = (
    "An automated delivery was interrupted and was not run again. Some "
    "actions may already have run; verify their effects."
)
# A person's chat message (Telegram, Discord, Slack, ...) whose turn was lost when Hermes restarted
# uncleanly: it settles interrupted, is never re-run, and the chat is told so and keeps going (#164405).
LOST_CHAT_TURN_NOTICE = (
    "Hermes restarted before it finished your last message, so that request was stopped and will "
    "not be run again. It may have partly run: check what it did before you send it again. The "
    "conversation is not paused, so your next message runs normally."
)


def untyped_failed_turn_display_kind(role: Any, content: Any) -> Optional[str]:
    """``FAILED_TURN_DISPLAY_KIND`` for a boundary row persisted before the closers typed it
    (exact notice text, so a real reply quoting it stays a reply); read-side only."""
    if role == "assistant" and isinstance(content, str) and content.strip() in (
        FAILED_TURN_NOTICE, PARTIAL_FAILED_TURN_NOTICE, AUTOMATION_INTERRUPTED_NOTICE, LOST_CHAT_TURN_NOTICE,
    ):
        return FAILED_TURN_DISPLAY_KIND
    return None


# FailoverReason / site code → one clause (no HTTP codes, no "provider" jargon). ``{subject}``
# is who was asking ("the job", "it"), ``{possessive}`` its possessive ("the job's", "its").
# Reasons absent here are NOT provider-shaped; callers fall back to the raw error text.
FAILURE_CAUSE_GLOSS: dict[str, str] = {
    FailoverReason.timeout.value: "the AI model service did not respond in time",
    FailoverReason.rate_limit.value: "the AI model service was rate-limited (too many requests)",
    FailoverReason.upstream_rate_limit.value: "the AI model service was rate-limited (too many requests)",
    FailoverReason.overloaded.value: "the AI model service is overloaded right now",
    FailoverReason.server_error.value: "the AI model service returned an internal error",
    FailoverReason.billing.value: "the AI model service says the account's usage or credit limit is reached",
    # Wire-level billing code (not a FailoverReason) that error_surface routes to the billing layer.
    "billing_unverified": "the AI model service says the account's usage or credit limit is reached",
    FailoverReason.auth.value: "the AI model service rejected the sign-in",
    FailoverReason.auth_permanent.value: "the AI model service rejected the sign-in",
    FailoverReason.upstream_blocked.value: "a firewall/CDN in front of the AI model service blocked the request",
    FailoverReason.region_blocked.value: "the AI model service does not serve requests from this region",
    FailoverReason.reasoning_configuration.value: (
        "the AI model service does not allow the configured reasoning level for this model"
    ),
    FailoverReason.guardrail_blocked.value: "the AI model service's prompt-injection guardrail rejected the request",
    FailoverReason.model_not_found.value: "the model {subject} uses was not found at the AI model service",
    FailoverReason.content_policy_blocked.value: "the AI model service's safety filter rejected the request",
    FailoverReason.provider_policy_blocked.value: (
        "the AI model service refused the request because of a policy on the account"
    ),
    FailoverReason.data_policy_denied.value: (
        "{possessive} context holds a connected-app result that needs a model that does not train on data"
    ),
    "context_overflow": "{possessive} request grew too large for the model",
    "payload_too_large": "{possessive} request grew too large for the model",
}


def failure_cause_gloss(reason: Any, *, subject: str = "it", possessive: str = "its") -> Optional[str]:
    """Plain clause for a classified ``failure_reason``; None when the reason has no gloss."""
    template = FAILURE_CAUSE_GLOSS.get(str(reason or ""))
    return template.format(subject=subject, possessive=possessive) if template else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
