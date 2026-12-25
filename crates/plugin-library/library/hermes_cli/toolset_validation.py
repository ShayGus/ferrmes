# Copied from Hermes Agent v1.0.8, file hermes_cli/toolset_validation.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Validation for the ``platform_toolsets`` config section."""

import ast
from typing import Optional


def parse_platform_toolsets_value(value: object) -> Optional[list[str]]:
    """The toolset list a saved ``platform_toolsets.<platform>`` value encodes, or None.

    Older ``hermes config set`` builds stored a bare ``[...]`` argument as a plain string, so an
    explicit selection like ``'["browser", "terminal"]'`` parses as str, not list (#115866).
    Every reader and writer of the section goes through this one parser so the runtime,
    ``hermes doctor`` and ``hermes plugins enable`` agree on what the user configured. Any other
    shape (null, scalar, unparseable string) is None: the caller decides how to report it.
    """
    if isinstance(value, list):
        return value
    if isinstance(value, str) and value.strip().startswith("["):
        try:
            parsed = ast.literal_eval(value.strip())
        except (ValueError, SyntaxError):
            return None
        if isinstance(parsed, list):
            return [str(item) for item in parsed]
    return None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
