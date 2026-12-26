# Copied from Hermes Agent v1.0.8, file sqlite_support.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""SQLite helpers shared by the storage backend and the other SQLite stores.

Opening a connection with the journal-mode policy (WAL, its DELETE fallbacks and the never-live-downgrade rule), the configured PRAGMAs and ``sessions.*`` settings, column migration, file permissions, the writability preflight, durability barriers, and the diagnostics callers print about SQLite builds, filesystems and lock holders.
"""

from __future__ import annotations

import contextlib
import logging
import os
import sqlite3
import stat
from pathlib import Path
from typing import Optional
from hermes_constants import get_hermes_home

# caplog tests pin the "hermes_state" logger name.
logger = logging.getLogger("hermes_state")


def add_column_if_missing(conn: sqlite3.Connection, table: str, column: str, ddl: str) -> bool:
    """``ALTER TABLE <table> ADD COLUMN <ddl>``, idempotent across races: True when this call added
    it, False on the ``duplicate column name`` a concurrent migrator caused.

    ``column`` is the human-readable name for the call site; ``ddl`` carries the actual definition. See
    #21708.
    """
    try:
        conn.execute(f"ALTER TABLE {table} ADD COLUMN {ddl}")
        return True
    except sqlite3.OperationalError as exc:
        if "duplicate column name" in str(exc).lower():
            return False
        raise


def read_only_db_uri(db_path) -> str:
    """``file:`` URI for a ``mode=ro`` open. ``as_uri()`` percent-encodes ``?``/``#`` in the home
    path; a raw ``f"file:{path}?mode=ro"`` truncates there and opens the wrong (empty) database."""
    return Path(db_path).resolve().as_uri() + "?mode=ro"


def _rw_or_vanished(p: Path) -> bool:
    """True when *p* is read-write for this user OR no longer exists.

    The preflight lists the files first and checks them after, and a live sibling connection's last ``close()``
    unlinks ``-wal``/``-shm`` in between (a concurrent quarantine can rename ``state.db`` aside the same way).
    ``os.access`` on the vanished path returns False, which is "gone", not "read-only". The final re-check covers
    a sidecar that vanished and was recreated by the next opener before ``exists()`` ran.
    """
    mode = os.R_OK | os.W_OK
    return os.access(p, mode) or not p.exists() or os.access(p, mode)


def preflight_db_writability(db_path: Path, *, db_label: str = "state.db", directory_only: bool = False) -> None:
    """Refuse-or-repair read-only DB files BEFORE the first connection opens.

    A stray read-only ``state.db`` / ``-wal`` / ``-shm`` (sudo run, restored backup, copied dotfiles) otherwise
    surfaces as an opaque "attempt to write a readonly database" inside ``_init_schema``, and the obvious wrong
    "fix" (deleting the ``-wal``) loses committed transactions. ``chmod u+rw`` repair only inside the Hermes home
    tree (Hermes owns those files; ``chmod`` fails on files the user doesn't own, bounding the repair exactly);
    otherwise fail fast naming the file and command. Never deletes/truncates a WAL sidecar — once writable, the
    normal open checkpoints it. ``:memory:``/``file:`` skipped. Shared with ``kanban_db``.

    Port of Kilo-Org/kilocode#12508's startup preflight. This preflight:
    """
    if str(db_path) == ":memory:" or str(db_path).startswith("file:"):
        return
    home: Optional[Path] = None
    with contextlib.suppress(Exception):  # pragma: no cover - defensive
        home = Path(get_hermes_home()).resolve()
    # SQLite needs a writable directory in every journal mode (WAL/SHM sidecars, or the DELETE-mode journal).
    sidecars = (db_path.with_name(db_path.name + "-wal"), db_path.with_name(db_path.name + "-shm"))
    files = () if directory_only else tuple((p, False) for p in (db_path, *sidecars) if p.is_file())
    for p, is_dir in [(db_path.parent, True), *files]:
        if (is_dir and not p.is_dir()) or _rw_or_vanished(p):
            continue
        x = "x" if is_dir else ""
        in_scope = False
        with contextlib.suppress(OSError, ValueError):
            in_scope = home is not None and p.resolve().is_relative_to(home)
            if in_scope:
                os.chmod(p, p.stat().st_mode | stat.S_IRUSR | stat.S_IWUSR | (stat.S_IXUSR if is_dir else 0))
        if in_scope and os.access(p, os.R_OK | os.W_OK):
            logger.info("%s preflight: repaired read-only %s (chmod u+rw%s)", db_label, p, x)
            continue
        wal_note = (" Do NOT delete the -wal file — it contains committed data that "
                    "will be merged into the database once it is writable." if p.name.endswith("-wal") else "")
        raise sqlite3.OperationalError(
            f"{db_label} is not writable: {'directory' if is_dir else 'file'} {p} is read-only for this user. Hermes "
            f"needs read-write access to open the database. Fix with: chmod u+rw{x} '{p}' (files owned by another "
            f"user may need sudo/chown).{wal_note}")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
