# Copied from Hermes Agent v1.0.8, file tools/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Tools package namespace. Kept side-effect free: importing ``tools`` must not
load the tool stack (some subsystems import it while ``hermes_cli.config`` is
still initializing). Import concrete submodules directly."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
