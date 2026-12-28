//! Intent: ferrmes-1ca.2, "no plugin loads before Rust and Python use one copy of SQLite", with a test that repeats the
//! fault first. Each case needs a Python of its own, so this test program starts itself again for each one.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::Duration,
};

use pyo3::prelude::*;
use rusqlite::Connection;
use tempfile::TempDir;

const CASE: &str = "FERRMES_TEST_CASE";
const DATABASE: &str = "FERRMES_TEST_DATABASE";

/// Answers of the Python that uv installs, about itself.
fn ask_python(question: &str) -> PathBuf {
    let output = Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("python.sh"))
        .args(["-I", "-c", &format!("import sys; print({question})")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

/// Starts this program again, for one of its two parts.
fn again(part: &str, case: &str, database: &Path) -> Output {
    Command::new(env::current_exe().unwrap())
        .args(["--exact", part, "--ignored", "--nocapture"])
        .env(CASE, case)
        .env(DATABASE, database)
        // Only the Python with its own SQLite reads it.
        .env("PYTHONHOME", ask_python("sys.base_prefix"))
        .output()
        .unwrap()
}

/// What the other process sees that wants to write while Rust is in the middle of a write.
#[derive(Debug, PartialEq)]
enum Other {
    Waits,
    Writes,
}

/// Rust starts a write, Python opens and closes the same file, and another process tries to write.
fn write_during_a_write(copies: &str, journal: &str) -> Other {
    let place = TempDir::new().unwrap();
    let database = place.path().join("state.db");
    let connection = Connection::open(&database).unwrap();
    connection
        .pragma_update(None, "journal_mode", journal)
        .unwrap();
    connection
        .execute_batch("CREATE TABLE words (word TEXT); INSERT INTO words VALUES ('old');")
        .unwrap();
    drop(connection);

    let output = again("first_process", &format!("{copies} {journal}"), &database);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    if text.contains("the other process waits") {
        let connection = Connection::open(&database).unwrap();
        let words: String = connection
            .query_row("SELECT group_concat(word) FROM words", [], |row| row.get(0))
            .unwrap();
        assert_eq!(words, "old,rust");
        Other::Waits
    } else {
        assert!(text.contains("the other process writes"), "{output:?}");
        Other::Writes
    }
}

#[test]
fn python_that_closes_the_database_keeps_the_lock_of_rust_in_wal_mode() {
    assert_eq!(write_during_a_write("one", "wal"), Other::Waits);
}

#[test]
fn python_that_closes_the_database_keeps_the_lock_of_rust_with_a_rollback_journal() {
    assert_eq!(write_during_a_write("one", "delete"), Other::Waits);
}

#[test]
fn a_second_sqlite_of_python_drops_the_lock_of_rust() {
    assert_eq!(write_during_a_write("two", "wal"), Other::Writes);
    assert_eq!(write_during_a_write("two", "delete"), Other::Writes);
}

/// The part of the tests above that runs in the process with Rust and Python.
#[test]
#[ignore = "the tests above start it"]
fn first_process() {
    let case = env::var(CASE).unwrap();
    let (copies, journal) = case.split_once(' ').unwrap();
    let database = PathBuf::from(env::var_os(DATABASE).unwrap());
    if copies == "one" {
        ferrmes_python_sys::start(&ask_python("sys.executable")).unwrap();
    } else {
        // The start that PyO3 has. Python then uses the module that it brings.
        Python::initialize();
    }

    let connection = Connection::open(&database).unwrap();
    let mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(mode, journal);
    connection
        .execute_batch("BEGIN IMMEDIATE; INSERT INTO words VALUES ('rust');")
        .unwrap();
    // Without this, a lock that never was would look like a lock that Python dropped.
    assert_eq!(other_process(&database), Other::Waits);

    Python::attach(|python| {
        let sqlite = python.import("sqlite3").unwrap();
        let opened = sqlite.call_method1("connect", (&database,)).unwrap();
        let words = opened
            .call_method1("execute", ("SELECT word FROM words",))
            .unwrap()
            .call_method0("fetchall")
            .unwrap();
        assert_eq!(words.to_string(), "[('old',)]");
        opened.call_method0("close").unwrap();
    });

    match other_process(&database) {
        Other::Waits => {
            connection.execute_batch("COMMIT").unwrap();
            println!("the other process waits");
        }
        Other::Writes => println!("the other process writes"),
    }
}

fn other_process(database: &Path) -> Other {
    let output = again("second_process", "", database);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    if text.contains("database is locked") {
        Other::Waits
    } else {
        assert!(text.contains("written"), "{output:?}");
        Other::Writes
    }
}

/// The process that wants to write. It has no Python.
#[test]
#[ignore = "the tests above start it"]
fn second_process() {
    let connection = Connection::open(env::var_os(DATABASE).unwrap()).unwrap();
    connection.busy_timeout(Duration::ZERO).unwrap();
    match connection.execute("INSERT INTO words VALUES ('other')", []) {
        Ok(_) => println!("written"),
        Err(error) => println!("{error}"),
    }
}
