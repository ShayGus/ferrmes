#!/usr/bin/env python3
"""Record the state.db backup interface of Hermes v1.0.8 in a disposable home."""
from contextlib import closing
import json
import logging
import os
from pathlib import Path
import sqlite3
import sys
import tempfile


def seed(path, epoch, text):
    with closing(sqlite3.connect(path)) as sql:
        sql.executescript('''CREATE TABLE sessions (id TEXT PRIMARY KEY);
            CREATE TABLE messages (session_id TEXT REFERENCES sessions(id), body TEXT);
            CREATE TABLE runtime_epoch (singleton INTEGER PRIMARY KEY, epoch INTEGER, instance_id TEXT);
            CREATE TABLE session_admissions (id INTEGER);
            CREATE TABLE worker_executions (id INTEGER);
            INSERT INTO sessions VALUES ('chat');''')
        sql.execute("INSERT INTO messages VALUES ('chat', ?)", (text,))
        sql.execute("INSERT INTO runtime_epoch VALUES (1, ?, 'owner')", (epoch,))
        sql.commit()


def read(path):
    with closing(sqlite3.connect(path)) as sql:
        return [sql.execute('SELECT body FROM messages ORDER BY rowid').fetchall(),
                sql.execute('SELECT * FROM runtime_epoch').fetchall()]


def record(home):
    from gateway.runtime_ownership import ProfileOwnership
    from hermes_cli.backup import create_quick_snapshot
    from persistence.sqlite.admin import SQLiteStoreAdmin as Admin

    logs = {}

    def observe(name, operation):
        lines = []

        class Capture(logging.Handler):
            def emit(self, record):
                lines.append(f'{record.levelname} {record.name}: {record.getMessage()}'.replace(str(home), '<home>'))

        targets = [logging.getLogger('hermes_cli.backup_restore'), logging.getLogger('hermes_cli.backup_sqlite')]
        handler = Capture()
        for target in targets:
            target.addHandler(handler)
        try:
            return operation()
        finally:
            for target in targets:
                target.removeHandler(handler)
            logs[name] = lines

    db, copied = home / 'state.db', home / 'copied.db'
    seed(db, 3, 'after snapshot')
    admin = Admin(db, read_only=False)
    with closing(sqlite3.connect(db)) as writer:
        writer.execute('PRAGMA journal_mode=WAL')
        writer.execute("INSERT INTO messages VALUES ('chat', 'in WAL')")
        writer.commit()
        copied_ok = admin.backup_to(copied)
    assert copied_ok
    answer = {'copy': [copied_ok, read(copied), copied.stat().st_mode & 0o777]}
    old = []
    for day in (1, 2, 3):
        previous = home / f'state.db.pre-update-emergency-2020-01-0{day}T00-00-00-000000Z-1.bak'
        previous.write_bytes(b'old backup')
        old.append(previous)
    emergency = admin.preflight_backup()
    answer['preflight'] = [read(Path(emergency['path'])), [p.exists() for p in old]]
    for name, contents in {'short': b'SQLite', 'zeroed': bytes(4096), 'empty': b''}.items():
        (home / f'{name}.db').write_bytes(contents)
    answer['missing_preflight'] = Admin(home / 'missing.db').preflight_backup()['message']
    answer['verify'] = {name: Admin.verify_file(home / f'{name}.db') for name in ('short', 'zeroed', 'empty')}
    answer['verify']['copy'] = Admin.verify_file(copied)
    answer['verify']['capped'] = Admin.verify_file(copied, max_bytes=1)
    for verdict in answer['verify'].values():
        if verdict['valid']:
            verdict['size'] = None
            if 'exceeds' in verdict['message']:
                verdict['message'] = 'size <bytes> bytes' + verdict['message'].split(' bytes', 1)[1]

    snap = home / 'snapshot.db'
    seed(snap, 1, 'before snapshot')
    owner = ProfileOwnership()
    owner.reserve([home])
    try:
        blocked = observe("reserved", lambda: admin.restore_from(snap))
        answer['reserved'] = [blocked, read(db)]
    finally:
        owner.close()
    answer['restore'] = [admin.restore_from(snap), read(db), read(snap), admin.restore_epoch_floor()]
    with closing(sqlite3.connect(snap)) as conn:
        conn.execute('UPDATE runtime_epoch SET epoch=5')
        conn.commit()
    answer['higher'] = [admin.restore_from(snap), read(db)]
    answer['bad_snapshot'] = [observe('bad_snapshot', lambda: admin.restore_from(home / 'zeroed.db')), read(db)]
    answer['counts'] = [admin.session_row_counts(), Admin(home / 'missing.db').session_row_counts()]
    answer['ledger'] = [Admin.has_runtime_ledger_table(db), Admin.has_runtime_ledger_rows(db)]
    with closing(sqlite3.connect(db)) as conn:
        conn.execute('INSERT INTO worker_executions VALUES (34)')
        conn.commit()
    answer['ledger'].append(Admin.has_runtime_ledger_rows(db))
    damaged = home / 'damaged'
    damaged.mkdir()
    bad = damaged / 'state.db'
    bad.write_bytes(db.read_bytes()[:4200])
    (damaged / 'config.yaml').write_text('test: true\n')
    direct = damaged / 'copy.db'
    copied_bad = observe("failed_copy", lambda: Admin(bad).backup_to(direct))
    from contextlib import redirect_stdout
    with redirect_stdout(sys.stderr):
        snap_id = create_quick_snapshot(hermes_home=damaged, label='conformance')
    manifest = json.loads((damaged / 'state-snapshots' / snap_id / 'manifest.json').read_text()) if snap_id else {}
    assert not snap_id or 'state.db' in manifest['failed_dbs']
    answer['damage'] = [copied_bad, direct.exists()]
    bad.write_bytes(b'not a database' * 64)
    answer['bad_epoch'] = [observe('bad_epoch', lambda: Admin(bad, read_only=False).restore_from(snap)),
                           bad.read_bytes() == b'not a database' * 64]
    from hermes_cli.sqlite_safe_read import connect_tracked
    held = damaged / 'open-here.db'
    held.write_bytes(bad.read_bytes())
    with closing(connect_tracked(str(held), tracking_path=held)):
        result = observe('local_holder', lambda: Admin(held, read_only=False).restore_from(snap))
    answer['local_holder'] = [result, held.read_bytes() == bad.read_bytes()]
    zero = damaged / 'zero-preflight' / 'state.db'
    zero.parent.mkdir()
    zero.write_bytes(bytes(4096))
    try:
        Admin(zero).preflight_backup()
    except RuntimeError as error:
        answer['zero_preflight'] = str(error)
    else:
        raise AssertionError('zeroed state.db was backed up')
    def error_class(operation):
        try:
            operation()
        except Exception as error:
            return type(error).__name__
        raise AssertionError('expected a backup admin error')

    answer['error_classes'] = [
        error_class(lambda: Admin(db).restore_from(snap)),
        error_class(lambda: Admin(bad).restore_epoch_floor()),
        error_class(lambda: Admin(zero).preflight_backup()),
    ]
    answer['logs'] = logs
    from persistence.sqlite.admin import _backup
    default_cap = _backup.DEFAULT_INTEGRITY_CHECK_MAX_BYTES
    preflight_home = home / 'preflight'
    preflight_home.mkdir()
    constrained = preflight_home / 'state.db'
    with closing(sqlite3.connect(constrained)) as sql:
        sql.executescript("""CREATE TABLE runtime_epoch (epoch INTEGER CHECK (epoch > 0));
            PRAGMA ignore_check_constraints=ON;
            INSERT INTO runtime_epoch VALUES (0);""")
    constrained_admin = Admin(constrained)
    at_limit = constrained.stat().st_size
    _backup.DEFAULT_INTEGRITY_CHECK_MAX_BYTES = at_limit
    try:
        constrained_admin.preflight_backup()
    except RuntimeError as error:
        refused = str(error)
    else:
        raise AssertionError('preflight accepted a violated constraint at the check limit')
    _backup.DEFAULT_INTEGRITY_CHECK_MAX_BYTES = at_limit - 1
    try:
        skipped = constrained_admin.preflight_backup()
    finally:
        _backup.DEFAULT_INTEGRITY_CHECK_MAX_BYTES = default_cap
    from unittest.mock import patch
    rollback = home / 'rollback.db'
    rollback_copy = home / 'rollback-copy.db'
    with closing(sqlite3.connect(rollback, isolation_level=None, timeout=0)) as writer:
        writer.executescript("""PRAGMA journal_mode=DELETE; CREATE TABLE messages (body TEXT);
            WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<1000)
            INSERT INTO messages SELECT hex(zeroblob(2048)) FROM seq;""")
        commits = 0
        real_connect = sqlite3.connect

        class ScheduledCopy(sqlite3.Connection):
            def backup(self, target, *, pages=-1, progress=None, **kwargs):
                def step(status, remaining, total):
                    nonlocal commits
                    if status == sqlite3.SQLITE_OK:
                        writer.execute("INSERT INTO messages VALUES ('live turn')")
                        commits += 1
                    progress(status, remaining, total)
                return super().backup(target, pages=pages, progress=step, **kwargs)

        def connect(path, *args, **kwargs):
            if 'mode=ro' in str(path):
                kwargs['factory'] = ScheduledCopy
            return real_connect(path, *args, **kwargs)

        with patch.object(sqlite3, 'connect', connect):
            copied = Admin(rollback).backup_to(rollback_copy)
        assert commits >= 2
        if copied:
            with closing(sqlite3.connect(rollback_copy)) as copied_db:
                assert copied_db.execute('PRAGMA integrity_check').fetchone() == ('ok',)
        else:
            assert not rollback_copy.exists()
        # Hermes' upstream test allows both endings. The measured step rate picks one.
        answer['rollback_between_steps'] = [[True, True, 'ok'], [False, False, None]]

    dst, src = home / 'live.db', home / 'callback-snapshot.db'
    with closing(sqlite3.connect(dst)) as conn:
        conn.executescript("PRAGMA journal_mode=WAL; CREATE TABLE note(body); INSERT INTO note VALUES ('live')")
    with closing(sqlite3.connect(src)) as conn:
        conn.executescript("PRAGMA page_size=4096; CREATE TABLE note(body); INSERT INTO note VALUES ('saved')")
    calls = 0

    def before_publish():
        nonlocal calls
        calls += 1
        if calls == 1:
            with closing(sqlite3.connect(src)) as conn:
                conn.executescript('PRAGMA page_size=8192; VACUUM')

    restored = Admin(dst, read_only=False).restore_from(src, before_publish=before_publish)
    with closing(sqlite3.connect(dst)) as conn:
        answer['fallback_callback'] = [restored, calls, conn.execute('SELECT body FROM note').fetchone()[0]]
    assert answer['fallback_callback'] == [True, 2, 'saved']
    answer['preflight_cap'] = {'default': default_cap, 'at_cap': refused,
                               'above_cap': Path(skipped['path']).is_file()}
    return answer


if __name__ == '__main__':
    sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
    with tempfile.TemporaryDirectory(prefix='ferrmes-backup-oracle-') as tmp:
        os.environ.update(HERMES_HOME=tmp, HERMES_TEST_ISOLATION='1')
        print(json.dumps(record(Path(tmp)), indent=2, sort_keys=True))
