# Copied from Hermes Agent v1.0.8, file agent/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Agent internals extracted from run_agent.py so it stays focused on AIAgent."""

from . import jiter_preload as _jiter_preload

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
