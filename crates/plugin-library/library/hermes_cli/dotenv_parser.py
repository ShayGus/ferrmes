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
from collections.abc import Callable, Mapping
from pathlib import Path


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


def parse_dotenv_file(
    path: Path, *, decode_utf16: bool = True, strip_nul: bool = True,
) -> list[tuple[str, str | None]]:
    """``(name, raw value)`` assignments of one dotenv file, uninterpolated, in file order.

    Raises ``OSError`` when *path* is missing or unreadable.
    """
    raw = path.read_bytes()
    return parse_dotenv_text(decode_dotenv_bytes(raw, decode_utf16=decode_utf16, strip_nul=strip_nul))


def resolve_dotenv_assignments(
    assignments: list[tuple[str, str | None]],
    lookup_env: Mapping[str, str],
    *,
    override: bool = True,
    live_env: dict[str, str] | None = None,
    live_names: Callable[[str], bool] | None = None,
) -> dict[str, str | None]:
    """Expand ``${VAR}`` / ``${VAR:-default}`` against *lookup_env* and earlier lines in the file.

    Under *override*, earlier lines in the file beat *lookup_env*; otherwise *lookup_env* wins.
    Bare key lines (``FOO`` with no ``=``, parsed as ``value=None``) are preserved as ``None`` in
    the returned mapping without masking *lookup_env* during expansion (python-dotenv#728).

    With *live_env* (and *override*), each line is also expanded against *live_env*, a name
    *live_names* marks takes that value (which later lines see), and *live_env* is updated with
    the file's live values.
    """
    from dotenv.variables import parse_variables

    def expand(value: str, lookup: Mapping[str, str | None]) -> str:
        return "".join(atom.resolve(lookup) for atom in parse_variables(value))

    resolved: dict[str, str | None] = {}
    resolved_values: dict[str, str] = {}
    live_values: dict[str, str] = {}
    for name, value in assignments:
        if value is None:  # bare key (no '='): keep None only if unset, never erase prior or mask lookup_env
            resolved.setdefault(name, None)
            continue
        live_val: str | None = None
        if live_env is not None:
            live_val = expand(value, {**live_env, **live_values})
            live_values[name] = live_val
        if live_env is not None and live_names is not None and live_names(name):
            resolved[name] = live_val
            if live_val is not None:
                resolved_values[name] = live_val
        else:
            overlay = {**lookup_env, **resolved_values} if override else {**resolved_values, **lookup_env}
            val = expand(value, overlay)
            resolved[name] = resolved_values[name] = val
    if live_env is not None:
        live_env.update(live_values)
    return resolved

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
