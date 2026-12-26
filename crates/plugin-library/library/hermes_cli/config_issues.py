# Copied from Hermes Agent v1.0.8, file hermes_cli/config_issues.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The issue record config validation emits (``hermes config check``, doctor, startup warnings).

Its own module so the facade (``hermes_cli.config``) and its check siblings share it without
a facade import from the siblings."""

from dataclasses import dataclass


@dataclass
class ConfigIssue:
    """A detected config structure problem."""
    severity: str  # "error", "warning"
    message: str
    hint: str

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
