//! Intent: ferrmes-mma.20 and ferrmes-1ca.2: one Python with the packages of its environment and the right
//! `sys.executable`, and ferrmes-mma.37: a plugin sees the settings of SQLite that it sees in Hermes.

use std::{fs, os::unix::fs::symlink, path::Path, process::Command};

use ferrmes_python_sys::{StartError, start};
use pyo3::{prelude::*, types::PyString};
use rusqlite::Connection;
use serde_json::Value;
use tempfile::TempDir;

/// One test, because a process can start Python once.
#[test]
fn python_of_an_environment_starts_once() {
    let place = TempDir::new().unwrap();
    let environment = place.path().join("environment");
    let found = Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("python.sh"))
        .args(["-I", "-c", "import sys; print(sys.prefix)"])
        .output()
        .unwrap();
    assert!(found.status.success(), "{found:?}");
    // The modules of the Python of this build, in another folder than its libpython.
    let modules = Path::new(str::from_utf8(&found.stdout).unwrap().trim_end()).join("lib");
    let program = environment.join("bin/python");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, "").unwrap();
    symlink(modules, environment.join("lib")).unwrap();

    start(&program).unwrap();
    assert!(matches!(start(&program), Err(StartError::StartedBefore)));

    let ask = |code: &str| {
        Python::attach(|python| {
            let code = std::ffi::CString::new(code).unwrap();
            let answer = python.eval(&code, None, None).unwrap();
            answer.cast::<PyString>().unwrap().to_string()
        })
    };
    assert_eq!(
        ask("__import__('sys').executable"),
        program.to_str().unwrap()
    );
    assert_eq!(
        ask("__import__('sys').prefix"),
        environment.to_str().unwrap()
    );
    assert_eq!(ask("__import__('sys').getfilesystemencoding()"), "utf-8");
    assert_eq!(
        ask("__import__('sqlite3').sqlite_version"),
        rusqlite::version()
    );
    let hermes: Value =
        serde_json::from_str(include_str!("../../plugins/tests/hermes/runtime.json")).unwrap();
    assert_eq!(
        ask("__import__('platform').python_version()"),
        hermes["python"].as_str().unwrap()
    );
    assert_eq!(
        ask(
            "str(__import__('sqlite3').connect(':memory:').execute('PRAGMA foreign_keys').fetchone()[0])"
        ),
        hermes["foreign_keys"].to_string()
    );
    // Another thread reaches Python while the thread that started it waits.
    std::thread::spawn(|| Python::attach(|_| ()))
        .join()
        .unwrap();
}

/// `one_sqlite.rs` shows that a plugin has this same SQLite. `test-kit/sqlite_oracle.py` wrote the names of Hermes.
#[test]
fn sqlite_has_each_function_and_table_module_of_hermes() {
    let hermes: Value = serde_json::from_str(include_str!("sqlite-of-hermes.json")).unwrap();
    let database = Connection::open_in_memory().unwrap();
    for (list, pragma) in [
        ("functions", "pragma_function_list"),
        ("modules", "pragma_module_list"),
    ] {
        let mut statement = database
            .prepare(&format!("SELECT count(*) FROM {pragma} WHERE name = ?"))
            .unwrap();
        let mut is_missing = |name: &str| {
            let count: i64 = statement.query_one([name], |row| row.get(0)).unwrap();
            count == 0
        };
        let mut names: Vec<_> = hermes[list].as_array().unwrap().iter().collect();
        assert_ne!(names, [] as [&Value; 0]);
        names.retain(|name| is_missing(name.as_str().unwrap()));
        assert!(names.is_empty(), "missing {list}: {names:?}");
    }
}
