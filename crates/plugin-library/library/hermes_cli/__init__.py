# Copied from Hermes Agent v1.0.8, file hermes_cli/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Hermes CLI - Unified command-line interface for Hermes Agent."""

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/__init__.py.
# Hermes reads its version from a file of its own installation. ferrmes has no such file.
__version__ = "1.0.8"
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
