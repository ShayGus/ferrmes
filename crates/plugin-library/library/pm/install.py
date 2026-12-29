# Copied from Hermes Agent v1.0.8, file pm/install.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""ensure(): make the installed state match the lockfile for a package,
and hand back its composed environment."""

from __future__ import annotations


def _extra_key(name: str) -> str:
    """The PEP 685 name uv matches an extra by (``foo_bar`` is ``foo-bar``)."""
    import re

    return re.sub(r"[-_.]+", "-", name).lower()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
