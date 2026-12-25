# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_compat.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Frozen exports for ``hermes update`` processes that predate the plugin compat layer's removal.

The Sep 2026 decomposition kept old import paths alive for external plugins until 2026-09-14; that
layer, and the scanner that reported plugins still using it, is gone. An updater already running from
an older checkout still lazy-imports these three names for its post-update notice after the swap
(``tests/compat/old_updater_surface.json``), so they stay as inert stubs with nothing left to report.
"""

from __future__ import annotations

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
