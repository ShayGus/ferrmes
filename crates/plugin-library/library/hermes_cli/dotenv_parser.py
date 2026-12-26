# Copied from Hermes Agent v1.0.8, file hermes_cli/dotenv_parser.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pure, stateless, side-effect-free ``.env`` tokenizer and ``${VAR}`` resolver.

This module is the single owner of ``python-dotenv`` parsing in Hermes:

* **Zero ``os.environ`` reads or writes.** Every variable-expansion API takes an explicit
  *lookup_env* mapping so launch-profile secrets can never leak into a routed profile.
* **Raw vs. resolved separation.** Raw parsing returns ``list[tuple[str, str | None]]``
  (never a ``dict``); resolved expansion returns ``dict[str, str]`` so callers cannot
  accidentally compare a runtime value against an unexpanded ``${VAR}`` template.
"""

from __future__ import annotations

import codecs
import io


def decode_dotenv_bytes(raw: bytes, *, decode_utf16: bool = True, strip_nul: bool = True) -> str:
    """Decode raw ``.env`` bytes: handle UTF-16 BOM, strip UTF-8 BOM, fall back to latin-1, strip NULs."""
    if decode_utf16 and (raw.startswith(codecs.BOM_UTF16_LE) or raw.startswith(codecs.BOM_UTF16_BE)):
        try:
            with io.TextIOWrapper(io.BytesIO(raw), encoding="utf-16", newline=None) as f:
                text = f.read()
        except UnicodeDecodeError:
            text = raw.decode("latin-1")
    else:
        try:
            # utf-8-sig strips a leading BOM (PowerShell 5.1 / Notepad); plain utf-8 would keep
            # U+FEFF on the first key name and silently drop it under its canonical name.
            text = raw.decode("utf-8-sig")
        except UnicodeDecodeError:
            text = raw.removeprefix(codecs.BOM_UTF8).decode("latin-1")
    if strip_nul:
        text = text.replace("\x00", "")
    return text


def parse_dotenv_text(text: str) -> list[tuple[str, str | None]]:
    """``(name, raw value)`` assignments of one dotenv document, uninterpolated, in file order."""
    # Imported lazily: gateway tests stub ``sys.modules["dotenv"]`` with a bare module exposing
    # only ``load_dotenv``, and ``gateway.run`` imports env_loader at import time.
    from dotenv.main import DotEnv

    return list(DotEnv(dotenv_path=None, stream=io.StringIO(text), interpolate=False).parse())

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
