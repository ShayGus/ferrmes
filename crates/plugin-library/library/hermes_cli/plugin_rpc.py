# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_rpc.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin JSON-RPC methods: a plugin's frontend calling its own Python half over the gateway socket, and
the reverse, the Python half asking its own frontend (``request_client``, the ``plugin.request`` server
request answered by the desktop half's ``ctx.onRequest``).

Bound into ``PluginContext`` (``from hermes_cli.plugin_rpc import ...``), so they are ordinary
``ctx.*`` methods and ``register_rpc`` gets the abandoned-load guard of every registrar. The session
authority serves the methods (``gateway/session_plugin_rpc.py``); unload drops them with the ledger.
"""

from __future__ import annotations


class PluginClientRequestError(Exception):
    """``ctx.request_client`` got no value. ``reason`` is ``"unanswered"`` (no window holding the chat
    answered: none attached, every one declined or has the desktop half off, the turn was stopped, or the
    deadline passed) or ``"failed"`` (the desktop half's handler threw: the message is its error)."""

    def __init__(self, message: str, reason: str = "failed"):
        super().__init__(message)
        self.reason = reason

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
