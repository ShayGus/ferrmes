# Copied from Hermes Agent v1.0.8, file tools/image_source.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Single resolver for every media source (data:/http(s)/file/local/container) -> bytes + mime.

Everything funnels through :func:`resolve_image_source` so size and magic-byte checks run
exactly once. Images are the default; video callers opt in via ``permitted=("video",)``.
Security (GHSA-gpxw-6wxv-w3qq): under a non-local backend vision is confined like the file
tools — host-read only inside a media cache (bind-mounted into the sandbox), anything else is
exec-read *inside the sandbox*, so ``vision_analyze('/etc/passwd')`` never reads the host. In a
hosted scope there are no host reads at all: every path is read in the agent's own sandbox.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional


class ImageResolutionError(Exception):
    def __init__(self, message: str, *, src: str = "", origin: str = ""):
        super().__init__(message)
        self.src, self.origin = src, origin


@dataclass
class ResolveContext:
    task_id: Optional[str] = None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
