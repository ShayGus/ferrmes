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

#[test]
fn whatsapp_matches_the_offline_hermes_command() {
    #[derive(serde::Deserialize)]
    struct Case {
        args: Vec<String>,
        exit: i32,
        stdout: String,
        stderr: String,
    }
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../crates/channels/hermes/whatsapp_cli.json")).unwrap();
    assert_eq!(cases.len(), 8);
    let abbreviated = cases
        .iter()
        .filter(|case| {
            case.args
                .get(1)
                .is_some_and(|arg| arg == "--passkey-browser")
        })
        .map(|case| {
            let mut args = case.args.clone();
            args[1] = "--passkey-b".into();
            Case {
                args,
                exit: case.exit,
                stdout: case.stdout.clone(),
                stderr: case.stderr.clone(),
            }
        });
    for case in cases.iter().chain(abbreviated.collect::<Vec<_>>().iter()) {
        let home = tempfile::tempdir().unwrap();
        let profile = home.path().join("profile");
        let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .env_clear()
            .env("HOME", home.path())
            .env("HERMES_HOME", &profile)
            .args(&case.args)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            case.stderr,
            "{:?}",
            case.args
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            case.stdout,
            "{:?}",
            case.args
        );
        assert_eq!(output.status.code(), Some(case.exit), "{:?}", case.args);
        assert!(!profile.exists(), "do not start pairing without a terminal");
    }
}
