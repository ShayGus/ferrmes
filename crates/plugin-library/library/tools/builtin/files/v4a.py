# Copied from Hermes Agent v1.0.8, file tools/builtin/files/v4a.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""V4A patch parser/applier (codex, cline). ``*** Begin Patch``/``*** End Patch`` wrap ops:
``*** Update File: p`` + hunks (``@@ hint @@``, `` ctx``, ``-old``, ``+new``); ``*** Add File: n``
+ ``+`` lines; ``*** Delete File: o``; ``*** Move File: a -> b``. Entry points:
``parse_v4a_patch(text) -> (ops, error)`` and ``apply_v4a_operations(ops, file_ops)``."""

from enum import Enum
from typing import Any, Mapping, Optional


class PatchShape(Enum):
    """The two edits a ``patch`` tool call can carry. Values are the legacy ``mode`` names."""
    REPLACE = "replace"
    V4A = "patch"


def patch_shape(args: Mapping[str, Any]) -> Optional[PatchShape]:
    """Which edit a ``patch`` call carries, read from its arguments; ``None`` when they fit
    neither shape, or both and no string ``mode`` of ``"replace"`` or ``"patch"`` picks one.

    Models that fill every schema field send unused ones as ``""`` or ``null``, so only a
    non-empty value counts. ``new_string`` is no signal: ``""`` is a real deletion. The
    unadvertised ``mode`` argument only breaks a tie, so recorded calls that sent a ``path``
    alongside a V4A body replay as they did.
    """
    body = args.get("patch")
    v4a = isinstance(body, str) and bool(body) and not body.isspace()
    replace = bool(args.get("path")) or bool(args.get("old_string"))
    if v4a != replace:
        return PatchShape.V4A if v4a else PatchShape.REPLACE
    if not v4a:
        return None
    mode = args.get("mode")
    return {"replace": PatchShape.REPLACE, "patch": PatchShape.V4A}.get(mode) if isinstance(mode, str) else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
