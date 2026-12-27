#!/usr/bin/env python3
"""Record observable disk and startup-watchdog answers from Hermes v1.0.8."""

import contextlib
import errno
import io
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from unittest.mock import patch

sys.path.insert(0, str(Path(sys.argv[1]).resolve()))

import hermes_startup_watchdog as watchdog
import storage_space
import storage_user_copy
from gateway.run_housekeeping_disk import tend_reserve
from hermes_cli.disk_full import survives_full_disk
from persistence import DiskFull
from persistence.sqlite._backend import translated

with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, {"HERMES_HOME": directory}):
    root = Path(directory)
    reserve = root / ".disk_reserve"
    config = root / "config.yaml"
    config.write_text("runtime:\n  disk_reserve_mb: 1\n", encoding="utf-8")
    tend_reserve()
    data = reserve.read_bytes()
    answer = {"reserve": {"bytes": len(data), "varied": len(set(data[:4096])) > 64}}
    config.write_text("runtime:\n  disk_reserve_mb: 0\n", encoding="utf-8")
    tend_reserve()
    answer["reserve"]["disabled_exists"] = reserve.exists()
    managed = root / "admin"
    managed.mkdir()
    (managed / "config.yaml").write_text("runtime: {disk_reserve_mb: 0}\n", encoding="utf-8")
    config.write_text("runtime: {disk_reserve_mb: 1}\n", encoding="utf-8")
    with patch.dict(os.environ, {"HERMES_MANAGED_DIR": str(managed)}):
        storage_space.ensure_reserve(1)
        tend_reserve()
        answer["reserve"]["managed_off_exists"] = reserve.exists()
        (managed / "config.yaml").write_text("runtime:\n", encoding="utf-8")
        tend_reserve()
        answer["reserve"]["managed_empty_exists"] = reserve.exists()
        config.write_text("runtime: [\n", encoding="utf-8")
        tend_reserve()
        answer["reserve"]["managed_empty_broken_root_exists"] = reserve.exists()
        config.write_text("runtime: {disk_reserve_mb: 1}\n", encoding="utf-8")

        from hermes_cli import managed_scope
        from hermes_cli.config import load_config
        from hermes_cli.env_loader import load_hermes_dotenv

        (managed / "config.yaml").write_text("runtime: [\n", encoding="utf-8")
        with patch.object(managed_scope.logger, "warning") as warnings:
            def admin_parse_warnings():
                return sum("IGNORING this managed file" in call.args[0] for call in warnings.call_args_list)

            tend_reserve()
            first = admin_parse_warnings()
            tend_reserve()
            second = admin_parse_warnings()
            (managed / "config.yaml").write_text("runtime: [bad\n", encoding="utf-8")
            tend_reserve()
            answer["reserve"]["managed_fault_warning_ticks"] = [
                first > 0, second > first, admin_parse_warnings() > second
            ]
        (root / ".env").write_text("FERRMES_TEST_ADMIN_DEADLINE=65\n", encoding="utf-8")
        (managed / "config.yaml").write_text(
            "gateway: {startup_watchdog_timeout_seconds: '${FERRMES_TEST_ADMIN_DEADLINE}'}\n", encoding="utf-8"
        )
        load_hermes_dotenv(hermes_home=root, load_external_secrets=False)
        answer["watchdog_managed_dotenv"] = load_config()["gateway"]["startup_watchdog_timeout_seconds"]
    storage_space.ensure_reserve(1)
    with contextlib.closing(sqlite3.connect(root / "state.db")) as db:
        db.execute("PRAGMA max_page_count = 2")
        db.execute("CREATE TABLE t(x)")
        try:
            with translated():
                db.execute("INSERT INTO t VALUES (zeroblob(1048576))")
        except DiskFull as error:
            answer["store"] = {"error": str(error), "reserve_exists": reserve.exists()}
    stdout = io.StringIO()
    stderr = io.StringIO()
    storage_space.ensure_reserve(1)

    @survives_full_disk
    def command():
        print(reserve.exists())

    with patch.object(storage_space.tempfile, "NamedTemporaryFile", side_effect=OSError(errno.ENOSPC, "No space")):
        with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(stdout):
            command()
            command()
    answer["command"] = {"reserve_exists_at_entry": stdout.getvalue().splitlines()[0] == "True",
                         "stderr": stderr.getvalue().replace(directory, "<home>")}
    answer["reserve"]["released_notice"] = storage_user_copy.reserve_release_notice().replace(directory, "<home>")

    @survives_full_disk
    def failing_write():
        raise OSError(errno.ENOSPC, "No space left on device", str(root / "config.yaml.tmp"))

    try:
        failing_write()
    except SystemExit as error:
        answer["command"]["write_error"] = str(error).replace(directory, "<home>") + "\n"
    answer["diagnosis"] = {}
    for error in ("disk I/O error", "unable to open database file", "database is locked", "database disk image is malformed"):
        room = storage_user_copy.describe_storage_failure(error).code
        with patch.object(storage_user_copy, "no_space_at", return_value=True):
            full = storage_user_copy.describe_storage_failure(error).code
        answer["diagnosis"][error] = {"room": room, "full": full}
    from persistence.sqlite import _registry, _schema

    old = root / "version-10.db"
    fixture = Path(__file__).resolve().parent.parent / "crates/storage/tests/hermes/old_files/version_10.sql"
    with contextlib.closing(sqlite3.connect(old)) as db:
        db.executescript(fixture.read_text(encoding="utf-8"))
    with patch.object(_schema, "report_startup_progress") as progress:
        holder = _registry.acquire(old)
        _registry.release(holder)
    answer["schema_phases"] = [[call.kwargs["phase"], call.args[0]] for call in progress.call_args_list]
    from persistence.sqlite._state import repair

    repair_home = root / "repair"
    repair_home.mkdir()
    repair_db = repair_home / "state.db"
    holder = _registry.acquire(repair_db)
    _registry.release(holder)
    with patch.object(repair, "report_startup_progress") as phases:
        with patch.object(watchdog, "report_startup_progress", phases):
            repaired = repair.repair_state_db_schema(repair_db)
    assert repaired["repaired"], repaired
    answer["repair_phases"] = [[call.kwargs["phase"], call.args[0]] for call in phases.call_args_list]
    answer["timeouts"] = {}
    for raw in ("", "120", "5", "soon", "-1", "NaN", "Infinity"):
        with patch.dict(os.environ, {watchdog.ENV_STARTUP_WATCHDOG_TIMEOUT_S: raw}):
            value = watchdog.resolve_startup_watchdog_timeout()
            answer["timeouts"][raw] = value if value < float("inf") else str(value)
    child = subprocess.run([
        sys.executable, "-c",
        "import logging, os, threading; import hermes_startup_watchdog as w; "
        "logging.basicConfig(level=logging.WARNING, format='%(levelname)s %(name)s: %(message)s'); "
        "os.environ[w.ENV_STARTUP_WATCHDOG_TIMEOUT_S] = 'soon'; w.resolve_startup_watchdog_timeout(); "
        "w.arm_startup_watchdog(0.1); w.report_startup_progress(0.15, 'brief_phase'); threading.Event().wait()",
    ], env={**os.environ, "PYTHONPATH": sys.path[0], watchdog.ENV_STARTUP_WATCHDOG: "1"},
        capture_output=True, timeout=15)
    dump = watchdog.get_startup_watchdog_dump_path(root).read_text(encoding="utf-8").splitlines()
    record = json.loads(dump[0])
    for variable in ("pid", "ts", "elapsed_s"):
        del record[variable]
    ledger = json.loads((root / "state/gateway.lifecycle.json").read_text(encoding="utf-8"))
    for variable in ("pid", "exited_at"):
        del ledger[variable]
    log = child.stderr.decode().splitlines()
    answer["watchdog_log"] = {
        "bad_timeout": next(line for line in log if "Ignoring non-numeric" in line),
        "lease": next(line for line in log if "holds a progress lease" in line),
        "hang": next(line for line in log if line.startswith("CRITICAL hermes_startup_watchdog:")),
    }
    answer["watchdog"] = {"exit": child.returncode, "record": record, "ledger": ledger,
                          "stack_dump": any(line.startswith(("Thread ", "Current thread ")) for line in dump[1:])}
    print(json.dumps(answer, indent=2, sort_keys=True))
