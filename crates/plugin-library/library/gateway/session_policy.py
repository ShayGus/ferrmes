# Copied from Hermes Agent v1.0.8, file gateway/session_policy.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Frozen, explicit local-client launch policy for the existing TurnRunner."""

# ``tool`` and ``oneshot`` stay stored under their own labels so pickers can hide them.
# Creation labels of the owner's own chats: the only LOCAL routes that carry OpenAI Daybreak (agent.daybreak),
# the approved account's own access (no third-party or downstream use). Not ``tool`` (third-party
# integrations), ``acp`` (editor clients), or the ``bot_room`` / ``a2a`` policies hosted rooms and peers stage.
DAYBREAK_LABELS = frozenset({'cli', 'tui', 'gui', 'oneshot'})

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
