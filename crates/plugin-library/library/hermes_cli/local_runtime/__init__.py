# Copied from Hermes Agent v1.0.8, file hermes_cli/local_runtime/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Managed llama.cpp runtime.

``binaries`` answers which backend this machine uses and which PM-pinned
engine is installed (the engine bytes live in pm's machine-wide store);
``bootstrap`` boots the managed server from what is installed — never a
download; ``supervisor`` spawns and supervises one llama-server in router
mode (readiness is a touch generation, never health-200 alone); ``detect``
finds an already-running llama-server (external or ours).

The package-level names resolve on first access. Shipped updaters import
``hermes_cli.local_runtime.processes`` from the NEW checkout after the pull,
while their process still holds the OLD ``hermes_platform`` and other
first-party modules. An eager re-export here would run every submodule
against those stale modules and crash the update on any name added since.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
