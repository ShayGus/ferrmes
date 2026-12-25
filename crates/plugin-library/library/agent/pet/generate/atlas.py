# Copied from Hermes Agent v1.0.8, file agent/pet/generate/atlas.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Deterministic spritesheet assembly — generated row strips → Hermes atlas.

Image models draw a row of poses well but can't do exact grid geometry, so the
model never owns the layout: it emits one loose strip per state and these ops
slice it into centered transparent 192x208 cells packed into the petdex/Codex
atlas (8 cols x 9 rows, 1536x1872; see ``constants.CODEX_STATE_ROWS``).
Segmentation/fit/residue logic adapted from OpenAI's ``hatch-pet`` skill (Apache-2.0).
"""

from __future__ import annotations

from pathlib import Path
from PIL import Image


def _load_rgba(image):
    """Open a path (or take an image) as RGBA."""
    if isinstance(image, (str, Path)):
        with Image.open(image) as opened:
            return opened.convert("RGBA")
    return image.convert("RGBA")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
