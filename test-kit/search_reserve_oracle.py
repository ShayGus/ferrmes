#!/usr/bin/env python3
"""Record reserve and result behavior at the Hermes v1.0.8 search boundary."""

from contextlib import closing, contextmanager
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
from unittest.mock import patch

sys.path.insert(0, str(Path(sys.argv[1]).resolve()))

from hermes_state import SessionDB
from persistence import DiskFull
from persistence.sqlite import _backend
from persistence.sqlite._holder import StoreHolder
import storage_space


def full():
    with closing(sqlite3.connect(":memory:")) as scratch:
        scratch.executescript("CREATE TABLE pages (body BLOB); PRAGMA max_page_count = 2;")
        scratch.execute("INSERT INTO pages VALUES (zeroblob(1048576))")


@contextmanager
def refuse_read(prefix):
    read = StoreHolder._read_ctx

    class Fault:
        def __init__(self, connection):
            self.connection = connection

        def __getattr__(self, name):
            return getattr(self.connection, name)

        def execute(self, sql, *args):
            if prefix in sql:
                full()
            return self.connection.execute(sql, *args)

    @contextmanager
    def with_fault(holder, *args, **kwargs):
        with read(holder, *args, **kwargs) as connection:
            yield Fault(connection)

    with patch.object(StoreHolder, "_read_ctx", with_fault):
        yield


def warnings(log):
    return sum("deleted its emergency reserve" in call.args[-1] for call in log.call_args_list)


with tempfile.TemporaryDirectory() as directory, patch.dict(
    os.environ, {"HOME": directory, "HERMES_HOME": directory, "HERMES_MANAGED_DIR": directory + "/no-admin"}
):
    path = Path(directory) / "state.db"
    reserve = Path(directory) / ".disk_reserve"
    with closing(SessionDB(db_path=path)) as db:
        db.create_session("deployment", "cli")
        db.append_message("deployment", "user", "the deploy is ready")
        db.append_message("deployment", "tool", "the deploy finished")
        storage_space.ensure_reserve(1)
        assert reserve.exists()
        with patch.object(_backend.logger, "warning") as log, refuse_read("FROM messages m"):
            try:
                db.search_messages("deploy", role_filter=["tool"])
            except DiskFull as error:
                final = {"error": type(error).__name__, "reserve_exists": reserve.exists(), "notices": warnings(log)}
        storage_space.ensure_reserve(1)
        assert reserve.exists()
        assert db.search_messages("ready")[0]["context"]
        with patch.object(_backend.logger, "warning") as log, refuse_read("WITH target AS"):
            found = db.search_messages("ready")
            context = {"hits": len(found), "context_rows": len(found[0]["context"]),
                       "reserve_exists": reserve.exists(), "notices": warnings(log)}
    print(json.dumps({"escaping_full": final, "context_full": context}, indent=2))
