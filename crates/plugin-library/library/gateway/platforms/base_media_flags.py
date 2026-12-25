# Copied from Hermes Agent v1.0.8, file gateway/platforms/base_media_flags.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-attachment inlining flags shared by inbound media transformations."""

from typing import Optional
from gateway.platforms.event import MessageEvent


def pad_inline_flags(event: MessageEvent) -> list[Optional[bool]]:
    """Represent unspecified legacy flags as None before appending or filtering media."""
    flags = list(getattr(event, "media_text_inlined", []) or [])
    return flags + [None] * (len(event.media_urls) - len(flags))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
