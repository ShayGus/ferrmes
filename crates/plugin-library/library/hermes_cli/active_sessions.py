# Copied from Hermes Agent v1.0.8, file hermes_cli/active_sessions.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cross-process active chat session leases.

The session database records persisted conversations; this module records
currently open chat surfaces, including idle CLI/TUI sessions that have not
written a transcript row yet.
"""

from __future__ import annotations

import errno
import os
from contextlib import suppress
from pathlib import Path
from typing import Optional


def _flock(fh, *, lock: bool, timeout: Optional[float] = None) -> None:
    """Exclusive whole-file lock/unlock on ``fh`` (fcntl on POSIX, msvcrt on Windows). With ``timeout``
    the lock is retried only while another holder has it, then BlockingIOError is raised, so a holder
    stopped mid-write (SIGSTOP, a debugger) cannot stall the caller; other errors raise at once."""
    if lock and timeout is not None:
        from pm.filesystem import lock_fd
        if not lock_fd(fh.fileno(), wait=True, timeout=timeout):
            raise BlockingIOError(errno.EWOULDBLOCK, f"file lock still held after {timeout}s")
        return
    if os.name == "nt":
        import msvcrt
        fh.seek(0)
        msvcrt.locking(fh.fileno(), msvcrt.LK_LOCK if lock else msvcrt.LK_UNLCK, 1)
    else:
        import fcntl
        fcntl.flock(fh.fileno(), fcntl.LOCK_EX if lock else fcntl.LOCK_UN)


class _FileLock:
    def __init__(self, path: Path, *, timeout: Optional[float] = None):
        self.path = path
        self.timeout = timeout
        self._fh = None

    def __enter__(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._fh = open(self.path, "a+b")
        try:
            _flock(self._fh, lock=True, timeout=self.timeout)
        except Exception as exc:
            self._fh.close()
            self._fh = None
            raise RuntimeError(f"file lock unavailable: {self.path}") from exc
        return self

    def __exit__(self, exc_type, exc, tb):
        fh, self._fh = self._fh, None
        if fh is not None:
            with suppress(Exception):
                _flock(fh, lock=False)
            fh.close()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
