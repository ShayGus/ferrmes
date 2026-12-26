# Copied from Hermes Agent v1.0.8, file tools/mcp/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""MCP client package.

Lazy PEP 562 facade: importing ``tools.mcp`` loads nothing eagerly so the ``mcp`` SDK stays off CLI startup.

Modules:
- ``models``: frozen domain specs (ServerSpec, TransportIdentity, ViewPolicy, ToolFilterPolicy), typed ``MCPRuntimeStore``, and scope helpers.
- ``manager``: per-profile ``MCPManager`` keyed by canonical ``HERMES_HOME`` plus discovery, status, probe, and registration.
- ``runtime`` / ``policy``: background event loop, process-tree reaping, reconcile, shutdown, trust & retry safety, costs.
- ``connection`` / ``transport`` / ``handlers``: ``MCPServerTask``, lazy SDK v2 loader, stdio/HTTP/SSE bring-up, OSV check, tool registration & invocation.
- ``structured_output``: tolerant ``outputSchema`` revalidation, so a result failing its own schema still serves its content.
- ``schema`` / ``errors`` / ``elicitation`` / ``events`` / ``auth/``: schema/content codecs, error taxonomy & liveness, form elicitation & sampling, webhooks, OAuth 2.1.
"""

from __future__ import annotations

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
