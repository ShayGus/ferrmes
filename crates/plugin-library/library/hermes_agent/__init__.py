# Copied from Hermes Agent v1.0.8, file hermes_agent/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The Hermes Agent package; today it holds only the module-rename compatibility layer."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
