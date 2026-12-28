# Copied from Hermes Agent v1.0.8, file hermes_platform/host/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cached facts about the machine running this Python process.

Facts use hardware sources without environment-variable input or subprocesses.
"""

from hermes_platform.host.facts import machine_name

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
