# Copied from Hermes Agent v1.0.8, file hermes_platform/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Machine facts and resource resolution for every Hermes surface.

Host facts describe the machine running this interpreter; resolution has no side effects, except
the git resolver's bounded ``xcode-select -p`` (see ``hermes_platform/AGENTS.md``).
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
