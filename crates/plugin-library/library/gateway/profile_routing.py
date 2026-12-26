# Copied from Hermes Agent v1.0.8, file gateway/profile_routing.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Profile-based routing: route senders/locations to different profiles.

Matching is conjunctive; the highest additive specificity wins (``gateway.profile_routes``
in config.yaml): user_id 16, thread_id 8, chat_id 4, guild_id 2, else the default profile.
For Discord threads/forum posts ``parent_chat_id`` carries the direct parent, so a
channel route also matches any thread/post under it.

A route applies only to messages received by the bot of its ``bot_profile`` (default: the
default profile's shared bot). Telegram DM ``chat_id == user_id`` for EVERY bot, so without
this a ``chat_id`` route meant for the shared bot would re-home the same user's DM with a
dedicated secondary bot into another profile (#104933).
"""

from __future__ import annotations


class ProfileRouteRejected(RuntimeError):
    """An explicit route matched a profile this gateway does not serve (``profile``, when known)."""

    @property
    def profile(self):
        return self.args[1] if len(self.args) > 1 else None

    def __str__(self):
        return str(self.args[0]) if self.args else ''

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
