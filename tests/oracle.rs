//! The gateway does the same as the gateway of Hermes. The results of Hermes are saved.
#![cfg(target_os = "linux")]

use std::process::Command;

/// Needs `python3`, version 3.11 or later. The steps are in `test-kit/oracle/`.
#[test]
fn the_same_steps_have_the_same_results_as_with_hermes() {
    let checked = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/test-kit/oracle/oracle.py"
        ))
        .args(["check", env!("CARGO_BIN_EXE_ferrmes")])
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}{}",
        String::from_utf8_lossy(&checked.stdout),
        String::from_utf8_lossy(&checked.stderr)
    );
}
