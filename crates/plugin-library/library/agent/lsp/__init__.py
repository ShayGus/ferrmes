# Copied from Hermes Agent v1.0.8, file agent/lsp/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Language Server Protocol (LSP) integration for Hermes Agent.

Real language servers (pyright, gopls, ...) run as subprocesses and their
``publishDiagnostics`` feed the post-write check of ``write_file`` / ``patch``
(entry point: :mod:`agent.lsp.check`).  LSP is **gated on git
workspace detection** so user-home cwd's (e.g. Telegram gateway chats) never
spawn daemons; ``get_service()`` returns the singleton or ``None`` when disabled.
"""

from __future__ import annotations

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
