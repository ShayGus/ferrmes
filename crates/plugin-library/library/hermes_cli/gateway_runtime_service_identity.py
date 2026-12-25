# Copied from Hermes Agent v1.0.8, file hermes_cli/gateway_runtime_service_identity.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Read-only binding checks; unknown supervisor syntax is not profile absence.

These checks recognize the installed Hermes launch formats, not arbitrary shell
programs. Manager-loaded values take precedence over filenames and disk copies.
"""

from __future__ import annotations

import os
from pathlib import Path
import stat
from typing import NoReturn


class Unverified(ValueError):
    """``str()`` stays the reason code callers map; ``check`` names the rule the definition broke."""

    def __init__(self, check: str):
        super().__init__("service_identity_unverified")
        self.check = check


def _unverified(check: str) -> NoReturn:
    raise Unverified(check)


def read_definition(path: Path) -> bytes:
    # Nonblocking open precedes fstat: a FIFO replacement must not consume the
    # entire startup deadline waiting for a writer. Symlinked installs work.
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_BINARY", 0))
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > 1024 * 1024:
            _unverified(f"{path} is not a regular file under 1 MiB")
        value = stream.read(1024 * 1024 + 1)
        if len(value) > 1024 * 1024:
            _unverified(f"{path} is larger than 1 MiB")
        return value

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
