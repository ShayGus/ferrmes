use std::process::Command;

#[test]
fn version_is_printed() {
    let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .arg("--version")
        .output()
        .expect("the compiled binary should run");
    assert!(output.status.success());
    assert_eq!(output.stdout, b"ferrmes 0.1.0\n");
    assert_eq!(output.stderr, b"");
}

#[test]
fn a_hermes_command_that_is_not_ported_is_rejected() {
    let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .args(["chat", "-q", "Hello?"])
        .output()
        .expect("the compiled binary should run");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    assert!(String::from_utf8_lossy(&output.stderr).contains("unrecognized subcommand 'chat'"));
}
