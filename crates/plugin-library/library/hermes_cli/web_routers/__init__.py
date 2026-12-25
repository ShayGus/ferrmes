# Copied from Hermes Agent v1.0.8, file hermes_cli/web_routers/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Extracted APIRouter modules for the dashboard web server.

Each exposes ``router`` (profiles also ``sessions_router``), mounted by ``web_server`` at the
point the routes were originally registered so match order is unchanged. Shared helpers/state
come through the late-binding seam in ``hermes_cli.web_deps``.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
