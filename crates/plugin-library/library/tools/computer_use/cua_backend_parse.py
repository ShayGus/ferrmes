# Copied from Hermes Agent v1.0.8, file tools/computer_use/cua_backend_parse.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pure parsing helpers for the cua-driver backend: MCP result flattening, ``list_windows`` /
``get_window_state`` payload normalisation, key combos. No I/O, no module state — every function
depends only on its inputs, so the MCP and CLI transports share them safely."""

from __future__ import annotations

from typing import Any, Optional


def _tool_envelope(data: Any, images: list[str], structured: Any, is_error: bool,
                   image_mime_types: Optional[list[str]] = None) -> dict[str, Any]:
    """The normalised tool-result dict every transport emits: ``{data, images, [image_mime_types,] structuredContent,
    isError}``. ``image_mime_types`` is only present when the transport can report it (MCP image parts)."""
    out: dict[str, Any] = {"data": data, "images": images}
    if image_mime_types is not None:
        out["image_mime_types"] = image_mime_types
    out["structuredContent"], out["isError"] = structured, is_error
    return out

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
