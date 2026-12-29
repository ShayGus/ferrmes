# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_admission.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Submit proposed plugin selections to the independent PM publisher."""

from __future__ import annotations

from typing import Optional


class AdmissionRefused(RuntimeError):
    """The candidate set was refused; config and environment untouched."""


class DependencyConflict(AdmissionRefused):
    """PM's resolver proved the candidate set cannot co-install with the pinned dependency set.

    The raw ``uv lock`` output names hashed workspace members, not the plugin the user asked for, so
    the message leads with the plugin and keeps the resolver's cause for the details.
    """

    def __init__(self, cause: str, *, plugin: Optional[str] = None):
        self.cause = cause
        self.plugin = plugin
        who = f"Plugin '{plugin}'" if plugin else "The plugin selection"
        super().__init__(
            f"{who} conflicts with the dependencies pinned by Hermes core or an enabled plugin, "
            f"so it was not admitted. Resolver: {cause}")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
