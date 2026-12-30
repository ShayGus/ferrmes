//! The cases of the repairs that no run of a command can show, because another program must write between two steps.
#![expect(
    clippy::unwrap_used,
    reason = "test setup and observations must succeed"
)]

use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::Command,
};

use ferrmes_storage::{
    Store, StoreError, StoreOptions,
    backup::quick_snapshot,
    profiles::{LegacyMain, Profile, RepairPlan},
};
use rusqlite::Connection;
use tempfile::TempDir;

const TABLES: &str = include_str!("hermes/tables.sql");
/// The home for a program that a test starts.
const HOME: &str = "FERRMES_REPAIR_HOME";

/// A home whose `state.db` has these rows.
fn home(rows: &str) -> (TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    fill(&path, rows);
    (home, path)
}

fn fill(path: &Path, rows: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(TABLES).unwrap();
    conn.execute_batch(rows).unwrap();
}

/// The id, the key and the end reason of each chat.
fn chats(path: &Path) -> Vec<[Option<String>; 3]> {
    let conn = Connection::open(path).unwrap();
    let mut statement = conn
        .prepare("SELECT id, session_key, end_reason FROM sessions ORDER BY id")
        .unwrap();
    let rows = statement
        .query_map([], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

/// `test_adopt_orphan_refusals_write_nothing` in `tests/contracts/gateway/test_routing.py` of Hermes.
#[test]
fn a_chat_that_changed_after_the_look_gets_no_place() {
    // Only the folder of the file says its profile, and a program cannot safely change its own variables.
    let Some(home_of_child) = env::var_os(HOME) else {
        let home = tempfile::tempdir().unwrap();
        let status = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "a_chat_that_changed_after_the_look_gets_no_place",
            ])
            .env(HOME, home.path())
            .env("HERMES_HOME", home.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    let path = Path::new(&home_of_child).join("state.db");
    fill(
        &path,
        "INSERT INTO sessions (id, source, session_key, profile_name, started_at, end_reason) VALUES
             ('donor', 'telegram', 'telegram:1', NULL, 100, 'idle'),
             ('foreign', 'telegram', 'telegram:2', 'someone-else', 100, NULL),
             ('keyed', 'telegram', 'telegram:3', NULL, 100, NULL),
             ('orphan', 'telegram', NULL, NULL, 200, NULL),
             ('other source', 'discord', 'discord:1', NULL, 100, NULL),
             ('without key', 'telegram', NULL, NULL, 100, NULL);",
    );
    let store = Store::open(&path, StoreOptions::default()).unwrap();
    assert_eq!(store.store_owner().as_deref(), Some("default"));
    let before = chats(&path);
    for (orphan, donor) in [
        ("orphan", "orphan"),
        ("orphan", ""),
        ("", "donor"),
        ("orphan", "deleted"),
        ("deleted", "donor"),
        ("orphan", "other source"),
        ("orphan", "without key"),
        ("orphan", "foreign"),
        ("keyed", "donor"),
    ] {
        assert!(
            !store.adopt_orphan(orphan, donor).unwrap(),
            "{orphan} {donor}"
        );
        assert_eq!(chats(&path), before, "{orphan} {donor}");
    }
    assert!(store.adopt_orphan("orphan", "donor").unwrap());
    // The second repair of two at the same time.
    assert!(!store.adopt_orphan("orphan", "keyed").unwrap());
    let after = chats(&path);
    let text = |text: &str| Some(text.to_owned());
    assert_eq!(
        after[0],
        [
            text("donor"),
            text("telegram:1"),
            text("superseded_by_repair")
        ]
    );
    assert_eq!(after[3], [text("orphan"), text("telegram:1"), None]);
    assert_eq!(after[2], before[2]);
}

/// `test_ledger_rows_that_appear_after_the_scan_still_block_the_copy` in
/// `tests/hermes_cli/test_sessions_repair_profiles.py` of Hermes. A copy whose delete then fails would leave two chats.
#[test]
fn a_chat_with_work_since_the_plan_stays_where_it_is() {
    let (default, path) = home(
        "INSERT INTO sessions (id, source, session_key, profile_name, started_at)
         VALUES ('late', 'telegram', 'agent:acme:telegram:dm:240', 'acme', 100);",
    );
    let (acme, acme_path) = home("");
    let profiles = [("default", &default), ("acme", &acme)].map(|(name, home)| Profile {
        name: name.to_owned(),
        home: home.path().to_owned(),
        options: StoreOptions::default(),
        is_standalone: false,
    });
    let mut plan = RepairPlan::scan(profiles.into(), LegacyMain::Report, true, false).unwrap();
    assert_eq!(plan.repairable(), 1);
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "INSERT INTO session_admissions (admission_id, request_id, principal_id, target_session_id, lineage_json,
                 payload_json, payload_digest, intent, status, outcome, owner_epoch, generation)
             VALUES ('a', 'r', 'p', 'late', '[]', '{}', 'd', 'queue', 'terminal', 'completed', 1, 1);",
        )
        .unwrap();
    let applied = plan.apply(&|_, _, _| Err(io::ErrorKind::Unsupported.into()));
    let [failure] = &*applied.failures else {
        panic!("{applied:?}");
    };
    assert_eq!(failure.subject, "late");
    assert!(
        failure.error.contains("admission/worker history"),
        "{}",
        failure.error
    );
    assert_eq!(chats(&path).len(), 1);
    assert_eq!(chats(&acme_path).len(), 0);
}

/// `_QUICK_DEFAULT_KEEP` and `_prune_quick_snapshots` in `hermes_cli/backup.py` of Hermes.
#[test]
fn a_new_snapshot_removes_the_oldest_of_more_than_20() {
    let (home, _) = home("");
    let root = home.path().join("state-snapshots");
    for day in 1..=21 {
        fs::create_dir_all(root.join(format!("202001{day:02}-000000-old"))).unwrap();
    }
    // These are no complete snapshots.
    for name in [".20190101-000000.1.partial", "20190101-000000.partial"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let new = quick_snapshot(home.path(), "new").unwrap().id.unwrap();
    let mut names: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    let mut expected = vec![
        ".20190101-000000.1.partial".to_owned(),
        "20190101-000000.partial".to_owned(),
    ];
    expected.extend((3..=21).map(|day| format!("202001{day:02}-000000-old")));
    expected.push(new);
    assert_eq!(names, expected);
}

/// `_backup_operation_lock` in `hermes_cli/backup.py` of Hermes.
#[test]
fn a_snapshot_does_not_run_beside_another_backup() {
    let (home, _) = home("");
    let turn = File::create(home.path().join(".backup.lock")).unwrap();
    turn.lock().unwrap();
    let error = quick_snapshot(home.path(), "new").unwrap_err();
    assert!(matches!(error, StoreError::Backup(_)), "{error:?}");
    assert_eq!(
        error.to_string(),
        "another ferrmes backup is already running"
    );
    assert!(!home.path().join("state-snapshots").exists());
    drop(turn);
    assert!(quick_snapshot(home.path(), "new").unwrap().id.is_some());
}
