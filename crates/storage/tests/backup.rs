//! FERR-17 part 8 and the rules in ferrmes-7th.15, compared with the pinned Hermes oracle.
#![expect(
    clippy::unwrap_used,
    reason = "test setup and observations must succeed"
)]
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

use ferrmes_storage::backup::{BackupAdmin, DEFAULT_MAX_BYTES, EmergencyBackup};
use rusqlite::Connection;
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(10);

fn answer(name: &str) -> Value {
    serde_json::from_str::<Value>(include_str!("hermes/backup_answers.json")).unwrap()[name].clone()
}

fn seed(path: &Path, epoch: i64, text: &str) -> Connection {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE sessions (id TEXT PRIMARY KEY);
            CREATE TABLE messages (session_id TEXT REFERENCES sessions(id), body TEXT);
            CREATE TABLE runtime_epoch (singleton INTEGER PRIMARY KEY, epoch INTEGER, instance_id TEXT);
            CREATE TABLE session_admissions (id INTEGER);
            CREATE TABLE worker_executions (id INTEGER);
            INSERT INTO sessions VALUES ('chat');").unwrap();
    conn.execute("INSERT INTO messages VALUES ('chat', ?)", [text])
        .unwrap();
    conn.execute("INSERT INTO runtime_epoch VALUES (1, ?, 'owner')", [epoch])
        .unwrap();
    conn
}

fn read(path: &Path) -> Value {
    let conn =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let texts: Vec<_> = conn
        .prepare("SELECT body FROM messages ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok([r.get::<_, String>(0)?]))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let epoch = conn
        .query_row("SELECT * FROM runtime_epoch", [], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap();
    json!([texts, [epoch]])
}

#[test]
fn back_001_wal_copy_and_emergency_retention() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let dst = home.path().join("copied.db");
    drop(seed(&dst, 1, "replace this older copy"));
    fs::set_permissions(&dst, fs::Permissions::from_mode(0o644)).unwrap();
    let writer = seed(&db, 3, "after snapshot");
    writer
        .execute_batch("PRAGMA journal_mode=WAL; INSERT INTO messages VALUES ('chat', 'in WAL')")
        .unwrap();
    let change = writer.unchecked_transaction().unwrap();
    change
        .execute(
            "INSERT INTO messages VALUES ('chat', 'not committed yet')",
            [],
        )
        .unwrap();
    let admin = BackupAdmin::new(&db, false);
    assert!(admin.backup_to(&dst, WAIT));
    let copy = json!([
        true,
        read(&dst),
        fs::metadata(&dst).unwrap().permissions().mode() & 0o777
    ]);
    println!("copy: {copy}");
    assert_eq!(copy, answer("copy"));
    drop(change);
    let old = [1, 2, 3].map(|day| {
        home.path().join(format!(
            "state.db.pre-update-emergency-2020-01-0{day}T00-00-00-000000Z-1.bak"
        ))
    });
    for p in &old {
        fs::write(p, b"old backup").unwrap();
    }
    let abandoned = home
        .path()
        .join("state.db.pre-update-emergency-killed.partial-journal");
    let young = home
        .path()
        .join("state.db.pre-update-emergency-running.partial");
    fs::write(&abandoned, b"interrupted").unwrap();
    fs::File::options()
        .write(true)
        .open(&abandoned)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_hours(3))
        .unwrap();
    fs::write(&young, b"recent").unwrap();
    let EmergencyBackup::Saved { path, bytes } = admin.preflight_backup().unwrap() else {
        panic!("expected a published copy")
    };
    assert_eq!(bytes, fs::metadata(&path).unwrap().len());
    let found = json!([read(&path), old.map(|p| p.exists())]);
    println!("emergency copy: {found}");
    assert_eq!(found, answer("preflight"));
    assert!(!abandoned.exists());
    assert!(young.exists());
    let verified = BackupAdmin::verify_file(&path, DEFAULT_MAX_BYTES);
    assert_eq!(verified.size, Some(bytes));
    assert_eq!(
        json!({"valid":verified.valid,"message":verified.message,"size":null}),
        answer("verify")["copy"]
    );
    let capped = BackupAdmin::verify_file(&path, 1);
    assert_eq!(
        json!({"valid":capped.valid,"message":format!("size <bytes> bytes{}", capped.message.split_once(" bytes").unwrap().1),"size":null}),
        answer("verify")["capped"]
    );
}

#[test]
fn back_002_missing_empty_zeroed_and_locked() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("missing.db");
    let dst = home.path().join("copied.db");
    let admin = BackupAdmin::new(&missing, false);
    let EmergencyBackup::Missing(message) = admin.preflight_backup().unwrap() else {
        panic!("created a backup without a source")
    };
    assert_eq!(json!(message), answer("missing_preflight"));
    assert!(!admin.backup_to(&dst, WAIT));
    assert!(!dst.exists());
    for (name, bytes) in [
        ("short", b"SQLite".as_slice()),
        ("empty", b""),
        ("zeroed", &[0; 4096]),
    ] {
        let p = home.path().join(format!("{name}.db"));
        fs::write(&p, bytes).unwrap();
        let v = BackupAdmin::verify_file(&p, DEFAULT_MAX_BYTES);
        let result = json!({"valid":v.valid,"message":v.message,"size":v.size});
        println!("{name}: {result}");
        assert_eq!(result, answer("verify")[name]);
    }
    let zero = home.path().join("zeroed.db");
    let error = BackupAdmin::new(&zero, false)
        .preflight_backup()
        .unwrap_err();
    assert_eq!(json!(error.to_string()), answer("zero_preflight"));

    let db = home.path().join("state.db");
    let writer = seed(&db, 1, "locked by a writer");
    writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert!(!BackupAdmin::new(&db, false).backup_to(&dst, Duration::from_millis(40)));
    assert!(!dst.exists());
}

#[test]
fn back_003_and_health_005_restore_fences_epoch_and_validates() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let snap = home.path().join("snapshot.db");
    seed(&db, 3, "after snapshot")
        .execute("INSERT INTO messages VALUES ('chat', 'in WAL')", [])
        .unwrap();
    drop(seed(&snap, 1, "before snapshot"));
    let admin = BackupAdmin::new(&db, true);
    let lock = fs::File::create(home.path().join("gateway.lock")).unwrap();
    lock.try_lock().unwrap();
    let result = json!([admin.restore_from(&snap, None).unwrap(), read(&db)]);
    println!("reserved: {result}");
    assert_eq!(result, answer("reserved"));
    lock.unlock().unwrap();
    let original = fs::read(&snap).unwrap();
    let result = json!([
        admin.restore_from(&snap, None).unwrap(),
        read(&db),
        read(&snap),
        admin.restore_epoch_floor().unwrap()
    ]);
    println!("restored: {result}");
    assert_eq!(result, answer("restore"));
    assert_eq!(fs::read(&snap).unwrap(), original);
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    Connection::open(&snap)
        .unwrap()
        .execute("UPDATE runtime_epoch SET epoch=5", [])
        .unwrap();
    assert_eq!(
        json!([admin.restore_from(&snap, None).unwrap(), read(&db)]),
        answer("higher")
    );
    let zeroed = home.path().join("zeroed.db");
    fs::write(&zeroed, [0; 4096]).unwrap();
    assert_eq!(
        json!([admin.restore_from(&zeroed, None).unwrap(), read(&db)]),
        answer("bad_snapshot")
    );
    let old = read(&db);
    assert!(
        BackupAdmin::new(&db, false)
            .restore_from(&snap, None)
            .is_err()
    );
    assert_eq!(read(&db), old);
    let damaged = b"not a database".repeat(64);
    fs::write(&db, &damaged).unwrap();
    assert_eq!(
        json!([
            admin.restore_from(&snap, None).unwrap(),
            fs::read(&db).unwrap() == damaged
        ]),
        answer("bad_epoch")
    );
    assert!(
        admin
            .restore_epoch_floor()
            .unwrap_err()
            .to_string()
            .contains("salvage transcripts")
    );
}

#[test]
fn dam_014_failed_copy_is_not_captured_and_keeps_earlier_backup() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    drop(seed(&db, 3, "after snapshot"));
    fs::File::options()
        .write(true)
        .open(&db)
        .unwrap()
        .set_len(4200)
        .unwrap();
    let earlier = home
        .path()
        .join("state.db.pre-update-emergency-2020-01-01T00-00-00-000000Z-1.bak");
    fs::write(&earlier, b"old backup").unwrap();
    let dst = home.path().join("copy.db");
    let admin = BackupAdmin::new(&db, false);
    let captured = admin.backup_to(&dst, WAIT);
    let failed = json!([captured, dst.exists()]);
    println!("damaged capture: {failed}");
    assert_eq!(failed, answer("damage"));
    assert_eq!(
        BackupAdmin::verify_file(&db, DEFAULT_MAX_BYTES).valid,
        Some(false)
    );
    assert!(admin.preflight_backup().is_err());
    assert_eq!(fs::read(&earlier).unwrap(), b"old backup");
}

#[test]
fn back_003_row_counts_and_ledger_probes() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let conn = seed(&db, 1, "before snapshot");
    let missing = home.path().join("missing.db");
    assert_eq!(
        json!([
            BackupAdmin::new(&db, false).session_row_counts(),
            BackupAdmin::new(&missing, false).session_row_counts()
        ]),
        answer("counts")
    );
    let table = BackupAdmin::has_runtime_ledger_table(&db).unwrap();
    let before = BackupAdmin::has_runtime_ledger_rows(&db);
    conn.execute("INSERT INTO worker_executions VALUES (34)", [])
        .unwrap();
    assert_eq!(
        json!([table, before, BackupAdmin::has_runtime_ledger_rows(&db)]),
        answer("ledger")
    );
    assert!(BackupAdmin::has_runtime_ledger_table(&missing).is_err());
    conn.execute_batch("DROP TABLE session_admissions").unwrap();
    assert!(!BackupAdmin::has_runtime_ledger_table(&db).unwrap());
}

#[test]
fn back_001_copy_finishes_while_another_process_commits() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let dst = home.path().join("copied.db");
    let setup = seed(&db, 1, "first message");
    setup
        .execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE pairs (turn INTEGER, part INTEGER);
        WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<4000)
        INSERT INTO messages SELECT 'chat', hex(zeroblob(2048)) FROM seq;",
        )
        .unwrap();
    drop(setup);
    let mut writer = OtherProcess::start(&db, "wal-writer");
    let copied = BackupAdmin::new(&db, false).backup_to(&dst, WAIT);
    writer.finish();
    assert!(copied);
    let copy = Connection::open(&dst).unwrap();
    let messages: i64 = copy
        .query_row("SELECT count(*) FROM messages", [], |row| row.get(0))
        .unwrap();
    assert_eq!(messages, 4001);
    let (pairs, turns): (i64, i64) = copy
        .query_row(
            "SELECT count(*), count(DISTINCT turn) FROM pairs",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    println!("copy contains {pairs} parts in {turns} complete turns");
    assert!(turns > 0);
    assert_eq!(pairs, 2 * turns);
    assert_eq!(
        BackupAdmin::verify_file(&dst, DEFAULT_MAX_BYTES).valid,
        Some(true)
    );
}

#[test]
fn back_001_rollback_snapshot_copies_past_the_first_step() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let dst = home.path().join("copy.db");
    let setup = seed(&db, 1, "first message");
    setup
        .execute_batch(
            "PRAGMA journal_mode=DELETE;
        WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<1000)
        INSERT INTO messages SELECT 'chat', hex(zeroblob(2048)) FROM seq;",
        )
        .unwrap();
    drop(setup);
    assert!(BackupAdmin::new(&db, false).backup_to(&dst, WAIT));
    assert_eq!(
        BackupAdmin::new(&dst, false).session_row_counts(),
        Some((1, 1001))
    );
    assert_eq!(
        BackupAdmin::verify_file(&dst, DEFAULT_MAX_BYTES).valid,
        Some(true)
    );
}

#[test]
fn back_003_before_publish_can_stop_restore_without_changing_pages() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let snap = home.path().join("snapshot.db");
    seed(&db, 3, "keep this message")
        .execute_batch("PRAGMA journal_mode=WAL")
        .unwrap();
    drop(seed(&snap, 1, "old message"));
    let before = read(&db);
    let mut calls = 0;
    fs::set_permissions(&snap, fs::Permissions::from_mode(0o644)).unwrap();
    let mut before_publish = || {
        calls += 1;
        let stage = fs::read_dir(home.path())
            .unwrap()
            .map(Result::unwrap)
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".restore-epoch-")
            })
            .unwrap();
        assert_eq!(
            stage.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(read(&db), before);
        let conn = Connection::open(&db).unwrap();
        conn.busy_timeout(Duration::ZERO).unwrap();
        assert_eq!(
            conn.execute_batch("BEGIN IMMEDIATE")
                .unwrap_err()
                .sqlite_error_code(),
            Some(rusqlite::ErrorCode::DatabaseBusy)
        );
        Err(std::io::Error::other("could not publish safety copy"))
    };
    assert!(
        !BackupAdmin::new(&db, true)
            .restore_from(&snap, Some(&mut before_publish))
            .unwrap()
    );
    assert_eq!(calls, 1);
    assert_eq!(read(&db), before);
}

#[test]
fn back_003_fallback_calls_before_publish_again_after_a_page_copy_error() {
    let home = tempfile::tempdir().unwrap();
    let dst = home.path().join("live.db");
    let snap = home.path().join("snapshot.db");
    Connection::open(&dst)
        .unwrap()
        .execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE note(body); INSERT INTO note VALUES ('live')",
        )
        .unwrap();
    Connection::open(&snap)
        .unwrap()
        .execute_batch(
            "PRAGMA page_size=4096; CREATE TABLE note(body); INSERT INTO note VALUES ('saved')",
        )
        .unwrap();
    let mut calls = 0;
    let mut before_publish = || {
        calls += 1;
        if calls == 1 {
            // Changing page size after the first step makes SQLite restart and refuse the WAL destination.
            Connection::open(&snap)
                .unwrap()
                .execute_batch("PRAGMA page_size=8192; VACUUM")
                .unwrap();
        }
        Ok(())
    };
    let restored = BackupAdmin::new(&dst, true)
        .restore_from(&snap, Some(&mut before_publish))
        .unwrap();
    let row: String = Connection::open(&dst)
        .unwrap()
        .query_row("SELECT body FROM note", [], |row| row.get(0))
        .unwrap();
    assert_eq!(json!([restored, calls, row]), answer("fallback_callback"));
}

#[test]
fn back_003_fallback_never_replaces_an_inode_with_a_foreign_holder() {
    use std::os::unix::fs::MetadataExt;
    let home = tempfile::tempdir().unwrap();
    let dst = home.path().join("foreign-open.db");
    let snap = home.path().join("snapshot.db");
    seed(&dst, 1, "live message")
        .execute_batch("PRAGMA journal_mode=WAL")
        .unwrap();
    let source = Connection::open(&snap).unwrap();
    source
        .execute_batch(
            "PRAGMA page_size=8192; CREATE TABLE note(body); INSERT INTO note VALUES ('restored')",
        )
        .unwrap();
    drop(source);
    let inode = dst.metadata().unwrap().ino();
    let original = fs::read(&dst).unwrap();
    let mut holder = OtherProcess::start(&dst, "hold-db");
    let admin = BackupAdmin::new(&dst, true);
    let interrupted = home.path().join(".foreign-open.db.snap_restore");
    fs::write(&interrupted, b"interrupted restore").unwrap();
    // SQLite cannot change the page size in WAL mode. The backup error takes the inode-replacement route.
    assert!(!admin.restore_from(&snap, None).unwrap());
    assert_eq!(dst.metadata().unwrap().ino(), inode);
    assert_eq!(fs::read(&dst).unwrap(), original);
    assert!(!interrupted.exists());
    holder.finish();
    fs::write(&interrupted, b"interrupted restore").unwrap();
    assert!(admin.restore_from(&snap, None).unwrap());
    assert!(!interrupted.exists());
    let conn = Connection::open(&dst).unwrap();
    assert_eq!(
        conn.query_row("SELECT body FROM note", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "restored"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn back_001_wal_recovery_waits_until_the_copy_deadline() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("state.db");
    let dst = home.path().join("copied.db");
    seed(&db, 1, "already committed")
        .execute_batch("PRAGMA journal_mode=WAL")
        .unwrap();
    let shm = home.path().join("state.db-shm");
    fs::write(&shm, vec![0; 32768]).unwrap();
    let mut holder = OtherProcess::start(&shm, "wal-recovery");
    let deadline = Duration::from_millis(60);
    let start = std::time::Instant::now();
    let admin = BackupAdmin::new(&db, false);
    assert!(!admin.backup_to(&dst, deadline));
    assert!(start.elapsed() >= deadline);
    assert!(!dst.exists());
    holder.finish();
    assert!(admin.backup_to(&dst, WAIT));
    assert_eq!(
        read(&dst),
        json!([[["already committed"]], [[1, 1, "owner"]]])
    );
}

struct OtherProcess(Child);

impl OtherProcess {
    fn start(database: &Path, action: &str) -> Self {
        let mut child = Self(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "sqlite_fixture_program", "--nocapture"])
                .env("FERRMES_BACKUP_FIXTURE_DB", database)
                .env("FERRMES_BACKUP_FIXTURE_ACTION", action)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let output = child.0.stdout.as_mut().unwrap();
        assert!(
            BufReader::new(output)
                .lines()
                .map(Result::unwrap)
                .any(|line| line == "ready")
        );
        child
    }

    fn finish(&mut self) {
        drop(self.0.stdin.take());
        assert!(self.0.wait().unwrap().success());
    }
}

impl Drop for OtherProcess {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

#[test]
fn sqlite_fixture_program() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let Some(database) = std::env::var_os("FERRMES_BACKUP_FIXTURE_DB") else {
        return;
    };
    let ready = || {
        writeln!(std::io::stdout(), "ready").unwrap();
        std::io::stdout().flush().unwrap();
    };
    let wait_for_parent = || std::io::copy(&mut std::io::stdin(), &mut std::io::sink()).unwrap();
    let action = std::env::var("FERRMES_BACKUP_FIXTURE_ACTION").unwrap();
    #[cfg(target_os = "linux")]
    if action == "wal-recovery" {
        use nix::{
            fcntl::{FcntlArg, fcntl},
            libc,
        };
        use std::os::fd::AsRawFd;
        let file = fs::File::options()
            .read(true)
            .write(true)
            .open(database)
            .unwrap();
        // SQLite's dead-man switch, writer and index recovery byte locks; from Hermes' WAL recovery fixture.
        for (kind, byte) in [
            (libc::F_RDLCK, 128),
            (libc::F_WRLCK, 120),
            (libc::F_WRLCK, 122),
        ] {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "POSIX lock constants fit c_short"
            )]
            let lock = libc::flock {
                l_type: kind as libc::c_short,
                l_whence: libc::SEEK_SET as libc::c_short,
                l_start: byte,
                l_len: 1,
                l_pid: 0,
            };
            fcntl(file.as_raw_fd(), FcntlArg::F_SETLK(&lock)).unwrap();
        }
        ready();
        wait_for_parent();
        return;
    }
    let mut conn =
        Connection::open_with_flags(database, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    match action.as_str() {
        "hold-db" => {
            assert_eq!(
                conn.query_row("SELECT body FROM messages", [], |row| row
                    .get::<_, String>(0))
                    .unwrap(),
                "live message"
            );
            ready();
            wait_for_parent();
        }
        "wal-writer" => {
            let stop = AtomicBool::new(false);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    wait_for_parent();
                    stop.store(true, Ordering::Relaxed);
                });
                for turn in 0.. {
                    let txn = conn.transaction().unwrap();
                    txn.execute("INSERT INTO pairs VALUES (?1, 1), (?1, 2)", [turn])
                        .unwrap();
                    txn.commit().unwrap();
                    if turn == 0 {
                        ready();
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::yield_now();
                }
            });
        }
        _ => unreachable!(),
    }
}
