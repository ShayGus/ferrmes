# Copied from Hermes Agent v1.0.8, file gateway/platforms/api_server_room_grants.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""RoomLink room-member grants and capability HTTP handlers."""

from __future__ import annotations

try:
    from aiohttp import web
except ImportError:
    web = None  # type: ignore[assignment]


def _json_error(_openai_error, message: str, *, status: int, **error_kwargs) -> web.Response:
    """JSON error response built with the injected ``_openai_error`` envelope builder."""
    return web.json_response(_openai_error(message, **error_kwargs), status=status)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
