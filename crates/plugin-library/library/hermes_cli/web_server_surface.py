# Copied from Hermes Agent v1.0.8, file hermes_cli/web_server_surface.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What each launch surface of the one web-server stack may do.

The host serving the app records its surface once on ``app.state.ui_surface`` (``hermes serve``
records ``serve``); unset, it reads as ``gateway`` on the gateway's own listener for native clients
(the app has a ``gateway_runner``, as the lifespan choice reads) and ``dashboard`` elsewhere (the
standalone ``hermes dashboard``). Every surface-dependent decision reads this table
instead of re-deriving it, and :func:`route_on` keeps a route off the surfaces that do not use
it. ``auth_required`` is decided at runtime by the auth gate, so the private-launch predicate is
a function over state, not a table field.
"""

from __future__ import annotations

from typing import Any


def surface(state: Any) -> str:
    """The surface *state*'s app serves (see the module docstring)."""
    recorded = getattr(state, "ui_surface", None)
    if recorded:
        return recorded
    return "gateway" if getattr(state, "gateway_runner", None) is not None else "dashboard"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
