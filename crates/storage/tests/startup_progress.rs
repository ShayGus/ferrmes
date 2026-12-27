use std::{sync::Mutex, time::Duration};

use ferrmes_storage::{Store, StoreOptions, startup_progress};
use serde_json::Value;

static PHASES: Mutex<Vec<(&'static str, f64)>> = Mutex::new(Vec::new());

// START-006 in ferrmes-7th.12.1: the startup watchdog gets a new lease before versioned changes.
#[test]
fn disk_watchdog_store_open_reports_each_migration_phase() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(include_str!("hermes/old_files/version_10.sql"))
        .unwrap();
    drop(db);
    startup_progress::install(|length: Duration, phase| {
        PHASES.lock().unwrap().push((phase, length.as_secs_f64()));
        true
    });
    let _store = Store::open(&path, StoreOptions::default()).unwrap();
    let recorded: Value = serde_json::from_str(include_str!(
        "../../../tests/gateway/hermes/disk-watchdog.json"
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&*PHASES.lock().unwrap()).unwrap(),
        recorded["schema_phases"]
    );
}
