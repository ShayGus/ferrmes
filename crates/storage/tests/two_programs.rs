//! Two programs that open one new file.
//!
//! This test has a file of its own. A new program has the open files of the old one for a moment, so it can disturb each
//! other test of the same program that closes a store and opens it again.

use std::{
    env, fs,
    io::{BufRead, BufReader, Lines, Write, stdin},
    path::Path,
    process::{ChildStdout, Command, Stdio},
};

use ferrmes_storage::{Store, StoreOptions};
use ferrmes_types::SessionId;
use rusqlite::Connection;

/// The file for a program that [`two_programs_can_make_the_same_file_at_the_same_time`] starts.
const FILE: &str = "FERRMES_NEW_FILE";

/// `test_concurrent_openers_zero_byte_startup_serialization` in `tests/persistence_sqlite/core/test_zeroed_state_db.py` of
/// Hermes.
#[test]
fn two_programs_can_make_the_same_file_at_the_same_time() {
    if let Some(path) = env::var_os(FILE) {
        let mut line = String::new();
        println!("ready");
        stdin().read_line(&mut line).unwrap();
        let store = Store::open(Path::new(&path), StoreOptions::default()).unwrap();
        assert_eq!(store.session(&SessionId::new("s").unwrap()).unwrap(), None);
        println!("open");
        stdin().read_line(&mut line).unwrap();
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    let mut programs = [(), ()].map(|()| {
        let mut program = Command::new(env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "--quiet"])
            .arg("two_programs_can_make_the_same_file_at_the_same_time")
            .env(FILE, &path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(program.stdout.take().unwrap()).lines();
        (program, output)
    });
    let wait_for = |output: &mut Lines<BufReader<ChildStdout>>, word: &str| {
        assert!(output.any(|line| line.unwrap().ends_with(word)), "{word}");
    };
    for (_, output) in &mut programs {
        wait_for(output, "ready");
    }
    for (program, _) in &mut programs {
        writeln!(program.stdin.as_mut().unwrap(), "go").unwrap();
    }
    // The last close deletes the log, and an open at this moment fails, as in Hermes. So both stay open until here.
    for (_, output) in &mut programs {
        wait_for(output, "open");
    }
    let conn = Connection::open(&path).unwrap();
    let versions = conn.query_one("SELECT count(*) FROM schema_version", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(versions.unwrap(), 1);
    drop(conn);
    for (mut program, _) in programs {
        drop(program.stdin.take());
        assert!(program.wait().unwrap().success());
    }
    // No opener took the new file of the other one for a damaged file, and moved it away.
    let names = fs::read_dir(home.path()).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let moved: Vec<String> = names
        .filter(|name| name.starts_with("state.db.zeroed-"))
        .collect();
    assert_eq!(moved, [""; 0]);
    assert!(fs::read(&path).unwrap().starts_with(b"SQLite format 3\0"));
}
