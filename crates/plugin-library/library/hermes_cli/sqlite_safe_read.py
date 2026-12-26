# Copied from Hermes Agent v1.0.8, file hermes_cli/sqlite_safe_read.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Lock-safe inspection of SQLite database files.

POSIX advisory locks are cancelled **process-wide** by ``close()`` on *any* fd for that file, so a
bare ``open(db_path, "rb") ... close()`` on a live database drops every lock SQLite holds from this
process (a VACUUM's EXCLUSIVE lock, an in-flight BEGIN IMMEDIATE's RESERVED lock). This module
tracks live connections so raw reads happen only when none exist.
"""

from __future__ import annotations


class LiveConnectionError(RuntimeError):
    """A raw file operation was attempted on a database with live connections."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
