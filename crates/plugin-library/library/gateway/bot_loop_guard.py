# Copied from Hermes Agent v1.0.8, file gateway/bot_loop_guard.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Sliding-window budget for bot-authored inbound messages.

``{PLATFORM}_ALLOW_BOTS`` only decides admission, so two Hermes profiles replying to each other never stop.
The guard counts admitted bot messages per conversation and drops further ones for ``cooldown_seconds``
once ``max_events`` land inside ``window_seconds``. Settings: config.yaml ``gateway.bot_loop_guard``.

The chain rules (``chain_admit``) end an exchange long before that budget: a human message starts a
new chain; each bot message after it is one hop and ``max_hops`` caps them; a bot repeating the same
text inside one chain is one hop, not a new ask; and with ``bot_replies_expect_reply`` false (the
default) a bot answering the reply this bot delivered to it is not answered again (#137027).

After a turn there fails on billing or authentication (``hold``), no bot message starts a turn in that
conversation until a human message arrives or a turn succeeds (or, for a limit with a reset time, until it resets):
every such turn would fail the same way (#143940).
"""

from __future__ import annotations


def configured_bot_user(platform_config, user_id) -> bool:
    """Whether ``user_id`` is in the adapter's ``bot_users`` list (config.yaml platform ``extra``): the
    opt-in that marks a peer bot on a platform whose events carry no bot flag (Mattermost, Matrix,
    Signal, IRC, ...), so this guard and the bot-peer delivery rules engage for it (#137027)."""
    if user_id is None or user_id == "":
        return False
    configured = (getattr(platform_config, "extra", None) or {}).get("bot_users")
    if isinstance(configured, str):
        configured = configured.split(",")
    return isinstance(configured, (list, tuple, set)) and str(user_id) in {str(v).strip() for v in configured}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
