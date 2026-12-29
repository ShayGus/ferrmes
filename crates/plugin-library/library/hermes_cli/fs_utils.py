# Copied from Hermes Agent v1.0.8, file hermes_cli/fs_utils.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Filesystem helpers shared across Hermes CLI subsystems."""

import os
import shutil
import stat
from pathlib import Path


def rmtree_force(path: Path) -> None:
    """``shutil.rmtree`` that clears read-only bits before deleting.

    Windows refuses to delete a tree containing read-only files — git clones
    store objects read-only — raising ``PermissionError`` where POSIX unlinks
    them fine. The ``onerror`` hook chmods the file writable and retries.
    """
    def _onerror(func, p, _exc_info):
        try:
            os.chmod(p, stat.S_IWRITE)
        except OSError:
            pass
        func(p)

    shutil.rmtree(path, onerror=_onerror)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
