# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_cmd_listing.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Read-only presentation: ``hermes plugins list``, ``show`` and ``compat``.

Sibling of :mod:`hermes_cli.plugins_cmd` (the facade re-exports the names other modules use and is
imported late here, never at module level).
"""

from __future__ import annotations


def _literal(value: object, style: str = ""):
    """Manifest metadata is text, even when it contains Rich syntax or emoji codes."""
    from rich.text import Text

    return Text().append("" if value is None else str(value), style=style)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
