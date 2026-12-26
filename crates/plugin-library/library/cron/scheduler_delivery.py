# Copied from Hermes Agent v1.0.8, file cron/scheduler_delivery.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cron delivery: target resolution (origin/home/explicit/bot-chat/room), transcript mirroring and
session seeding, live-adapter / relay / standalone send lanes, and ``_deliver_result``.

Split out of ``cron.scheduler``. Import names from this module directly (``cron.scheduler`` only
imports the few it calls itself). Origin-resident helpers and sibling split modules are reached
late-bound (``_sched`` / module refs at the bottom) so monkeypatching the defining module works.
"""

from __future__ import annotations

# Validates user-supplied delivery platform names, preventing env-var enumeration via crafted names.
# Plugin platforms are known through ``PlatformEntry.cron_deliver_env_var``, or as registered plugin
# platforms that deliver only to their config.yaml ``home_channel`` (WeCom callback); ``webhook`` is
# core-only and has neither.
_KNOWN_DELIVERY_PLATFORMS = frozenset({"webhook"})
# Pseudo-platform: deliver output as a real inbound turn into a profile's "Bot Chat" (not a mirror).
# ``bot-chat`` = own profile; ``bot-chat:<name>`` = named profile on THIS machine.
BOT_CHAT_PLATFORM = "bot-chat"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
