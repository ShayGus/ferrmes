//! Intent: ferrmes-mma.20 and ferrmes-1ca.2: one Python with the packages of its environment and the right
//! `sys.executable`, and ferrmes-mma.37: a plugin sees the settings of SQLite that it sees in Hermes.

use std::{path::Path, process::Command};

use ferrmes_python_sys::{StartError, start};
use pyo3::{prelude::*, types::PyString};
use tempfile::TempDir;

/// One test, because a process can start Python once.
#[test]
fn python_of_an_environment_starts_once() {
    let place = TempDir::new().unwrap();
    let environment = place.path().join("environment");
    let made = Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("python.sh"))
        .args(["-I", "-m", "venv", "--without-pip"])
        .arg(&environment)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let program = environment.join("bin/python");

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
    // Python 3.14.6 of uv answers 0.
    assert_eq!(
        ask(
            "str(__import__('sqlite3').connect(':memory:').execute('PRAGMA foreign_keys').fetchone()[0])"
        ),
        "0"
    );
    // Another thread reaches Python while the thread that started it waits.
    std::thread::spawn(|| Python::attach(|_| ()))
        .join()
        .unwrap();
}
