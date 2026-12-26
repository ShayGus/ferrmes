# Copied from Hermes Agent v1.0.8, file plugins/platforms/telegram/adapter.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Telegram platform adapter (python-telegram-bot): inbound messages/media/commands, outbound replies."""

from gateway.authz_mixin import _coerce_allow_set

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
