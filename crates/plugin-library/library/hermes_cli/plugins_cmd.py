# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_cmd.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""``hermes plugins`` CLI subcommand — install, update, remove, and list plugins.

Facade: shared primitives (errors, console/config helpers, manifest reading, discovery, enable/disable
selection) and the dispatch table live here; each verb family lives in a ``plugins_cmd_<topic>.py``
sibling (install, update, remove, git, capabilities, toggle, listing, catalog)."""

from __future__ import annotations

from typing import Optional
from hermes_cli.plugins_cmd_git import _read_install_metadata


class PluginOperationError(Exception):
    """Recoverable plugin install/update failure (CLI exits; HTTP maps to 4xx).

    ``failure_class`` names the raise site for the extension-install metric (a closed name from
    ``shared_metrics_contract.EXTENSION_PLUGIN_FAILURE_CLASSES``); untagged sites read ``other``.
    """

    failure_class = "other"

    def __init__(self, *args, failure_class: Optional[str] = None):
        super().__init__(*args)
        if failure_class is not None:
            self.failure_class = failure_class

    def as_markup(self) -> str:
        # The report already escaped its raw fields. Rich consumes a backslash
        # even before non-tags like [1], so quote every opening bracket only.
        return str(self).replace("[", r"\[[none][/]")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
