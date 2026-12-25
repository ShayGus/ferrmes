# Copied from Hermes Agent v1.0.8, file pm/plugin_inputs.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What a venv sync or currency probe should take as its plugin members.

Each request names exactly one source, so conflicting member inputs cannot be
expressed. Stdlib only: the client, the worker and the engine all import it.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass


@dataclass(frozen=True)
class Selection:
    """Publish a proposed plugin enablement with the members it implies."""
    data: Mapping

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
