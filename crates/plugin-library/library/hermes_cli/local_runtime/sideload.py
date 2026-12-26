# Copied from Hermes Agent v1.0.8, file hermes_cli/local_runtime/sideload.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Companion files for GGUFs the catalog has never heard of: the vision projector (mmproj) and the
MTP head a model drafts from.

A catalog entry declares its companions. A model fetched from "Find more models" or linked in
with "Add model file" has no entry, so without this module nothing ever attached its projector:
the model ran text-only, and a hand-added ``mmproj =`` line vanished the next time the router
regenerated ``presets.ini``.

A sideloaded model's companions come from, in order:

1. ``<runtimes_root>/sideload_assets.json``::

       {"<model_id>": {"mmproj": "<name or absolute path>", "mtp_head": "<name or absolute path>"}}

   Relative names live in ``models/assets/``. Hermes writes an entry when it fetches or links a
   companion for a model and never regenerates the file, so a hand edit survives restarts.
2. A co-located file: beside the model's own file, beside the file a symlinked model points at,
   or in ``models/assets/``. A companion whose name names the model
   (``mmproj-<model>-F16.gguf``, ``mtp-<model>-Q8_0.gguf``) belongs to it wherever it sits; a
   generic one (``mmproj-F16.gguf``) only in a folder that holds that one model, since a projector
   attached to the wrong model fails the model's load. A co-located companion whose recorded width
   differs from the model's is skipped either way (``fits_model``).

Deleting a sideloaded model removes its model file and its declaration entry, never a companion
file: a projector may be the user's own or shared with another model, and nothing on disk says which.
"""

from __future__ import annotations

import re
from pathlib import Path

_MMPROJ_RE = re.compile(r"(?:^|[-_.])mmproj(?:[-_.]|$)", re.IGNORECASE)
_MTP_HEAD_RE = re.compile(r"^mtp[-_.]", re.IGNORECASE)
_SPLIT_RE = re.compile(r"-\d{5}-of-\d{5}$", re.IGNORECASE)
# Precision and quant tokens, which differ between a model and its companions.
_QUANT_TOKEN_RE = re.compile(
    r"(?:^|[-_.])(?:UD[-_])?(?:I?Q\d[A-Z0-9_]*|BF16|FP16|F16|F32|FP32)(?=[-_.]|$)", re.IGNORECASE)
_COMPANION_TOKEN_RE = re.compile(r"(?:^|[-_.])(?:mmproj|mtp)(?=[-_.]|$)", re.IGNORECASE)


def companion_kind(name: str) -> str | None:
    """``"mmproj"`` or ``"mtp_head"`` for a companion GGUF's file name, None for a model file."""
    if not name.lower().endswith(".gguf"):
        return None
    if _MMPROJ_RE.search(name):
        return "mmproj"
    if _MTP_HEAD_RE.search(name):
        return "mtp_head"
    return None


def is_companion_file(name: str, siblings: list[Path]) -> bool:
    """Whether a GGUF among ``siblings`` is a companion rather than a model. A projector never
    serves on its own. An ``mtp-`` file is a head only beside a model it names (or when its name
    names nothing): a model of its own may start with those letters too."""
    kind = companion_kind(name)
    if kind is None:
        return False
    base = name_base(name)
    if kind == "mmproj" or not base:
        return True
    return any(companion_kind(s.name) is None and name_base(s.name) == base for s in siblings)


def name_base(name: str) -> str:
    """What a model and its companions' file names share: the name without its extension,
    split-part suffix, quant, precision and companion tokens, folded to lowercase alphanumerics.
    Empty for a generic companion name such as ``mmproj-F16.gguf`` or ``mmproj-model-f16.gguf``."""
    stem = re.sub(r"\.gguf$", "", name, flags=re.IGNORECASE)
    stem = _SPLIT_RE.sub("", stem)
    stem = _QUANT_TOKEN_RE.sub("", stem)
    stem = _COMPANION_TOKEN_RE.sub("", stem)
    folded = re.sub(r"[^a-z0-9]", "", stem.lower())
    # llama.cpp's converter names a projector ``mmproj-model-f16.gguf`` by default (ggml-org's
    # repos ship it so): "model" names no model, so it is generic.
    return "" if folded == "model" and companion_kind(name) else folded

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
