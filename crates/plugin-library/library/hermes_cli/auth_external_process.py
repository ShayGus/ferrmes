# Copied from Hermes Agent v1.0.8, file hermes_cli/auth_external_process.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Executable lookup and launch-env policy for ``external_process`` (ACP) providers.

A GUI/service launch (LaunchAgent, Desktop backend, Desktop over SSH) has a bare PATH, so the
profile's command resolves through PATH, then the user-local bin, then Claude Code's install
prefixes."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/auth_external_process.py.
def env_writer_launch_denylist():
    # This is the launch-only set of Hermes v1.0.8 without a plugin-registered auth profile.
    return frozenset(("COPILOT_CLI_PATH", "HERMES_COPILOT_ACP_ARGS", "HERMES_COPILOT_ACP_COMMAND"))
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
