# Copied from Hermes Agent v1.0.8, file tools/browser_tool.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Frozen old-updater compatibility stub (tests/compat/old_updater_surface.json, ``bare`` list).

The built-in browser_* tools and agent-browser are gone; ``browser_exec`` (``tools/browser_use_cli.py``)
is the browser. A pre-PM ``hermes update`` still running mid-swap imports this module and the name below
from the NEW tree, so both must keep existing. Nothing else belongs here.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
