# Copied from Hermes Agent v1.0.8, file gateway/platforms/shared_ingress.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared-listener ingress for inbound-port platforms under ``gateway.multiplex_profiles``.

The default profile owns the ONE HTTP listener (api_server, and the webhook adapter's port). A
secondary profile's port-binding adapter (Twilio SMS, LINE, Teams, BlueBubbles, Microsoft Graph,
WhatsApp Cloud, WeCom callback, Feishu webhook mode) therefore cannot bind its own port; instead the
runner constructs it in *shared-listener mode*: ``bind_listener`` publishes the adapter's fully wired
``web.Application`` instead of starting a ``TCPSite``, and the default listener forwards
``/p/<profile>/<path>`` to it through ``dispatch_profile_ingress``.

Invariants: the forwarded request runs under the NAMED profile's runtime scope and is verified by
that profile's adapter with that profile's secret; the un-prefixed path keeps serving the default
profile untouched; a profile with no adapter for the path gets a 404, never the default's adapter.
"""

from __future__ import annotations

from typing import Any, Optional


def shared_ingress_profile(adapter: Any) -> Optional[str]:
    """Profile name when *adapter* was constructed in shared-listener mode, else None."""
    return getattr(adapter, "_shared_listener_profile", None) or None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
