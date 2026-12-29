# Copied from Hermes Agent v1.0.8, file tools/mcp/models.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""MCP domain models, typed ``MCPRuntimeStore``, scope helpers, and engine constants."""

from __future__ import annotations

import logging
import os
from typing import Any
from utils.booleans import parse_bool_token

logger = logging.getLogger("tools.mcp.client")
ServerKey = str | tuple[str, str]


def _prepend_path(env: dict, directory: str) -> dict:
    updated = dict(env or {})
    if directory:
        parts = [part for part in updated.get("PATH", "").split(os.pathsep) if part]
        if directory not in parts:
            parts = [directory, *parts]
        updated["PATH"] = os.pathsep.join(parts) if parts else directory
    return updated


def _parse_boolish(value: Any, default: bool = True) -> bool:
    if value is None:
        return default
    if isinstance(value, (bool, int, float)):
        return bool(value)
    if isinstance(value, str):
        parsed = parse_bool_token(value)
        if parsed is not None:
            return parsed
    logger.warning("MCP config expected a boolean-ish value, got %r; using default=%s", value, default)
    return default


def mcp_server_enabled(cfg: dict) -> bool:
    return (
        _parse_boolish(cfg.get("enabled", True), default=True)
        and not _parse_boolish(cfg.get("disabled", False), default=False)
    )


def write_mcp_server_enabled(cfg: dict, on: bool) -> None:
    cfg["enabled"] = bool(on)
    cfg.pop("disabled", None)


def _key_name(key: ServerKey) -> str:
    return key[1] if isinstance(key, tuple) else key

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
