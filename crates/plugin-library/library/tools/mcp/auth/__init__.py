# Copied from Hermes Agent v1.0.8, file tools/mcp/auth/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""MCP OAuth package facade (lazy PEP 562 exports to keep mcp SDK off startup)."""

from __future__ import annotations

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
