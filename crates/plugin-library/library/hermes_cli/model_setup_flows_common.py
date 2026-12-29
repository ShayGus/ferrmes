# Copied from Hermes Agent v1.0.8, file hermes_cli/model_setup_flows_common.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared skeleton for the ``_model_flow_*`` wizards: banner, credentials, model list, picker,
persist, confirmation — one copy of each step. Prompt strings and the config keys written (and
their insertion order = config.yaml key order) are behavior; keep them byte-identical.

main_provider_setup / auth / config imports are lazy on purpose: main.py imports the flows (import
cycle) and tests patch ``hermes_cli.config.load_config`` etc. at call time.
"""

from __future__ import annotations

import subprocess


def _radiolist(title: str, items: list, default_idx: int = 0, **kw):
    """``curses_radiolist`` index (-1 = cancelled), or None when curses is unavailable so the
    caller can fall back to a numbered prompt."""
    try:
        from hermes_cli.curses_ui import curses_radiolist
        return curses_radiolist(title, items, selected=default_idx, cancel_returns=-1, **kw)
    except (ImportError, NotImplementedError, OSError, subprocess.SubprocessError):
        return None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
