mod common;
use common as brand_oracle;

use std::{
    fs::OpenOptions,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    os::unix::fs::OpenOptionsExt as _,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use rustix::fs::{CWD, Mode, OFlags, mkfifoat};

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
            brand_oracle::apply_str(&case.stderr),
            "{:?}",
            case.args
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            brand_oracle::apply_str(&case.stdout),
            "{:?}",
            case.args
        );
        assert_eq!(output.status.code(), Some(case.exit), "{:?}", case.args);
        assert!(!profile.exists(), "do not start pairing without a terminal");
    }
}

#[test]
fn whatsapp_business_matches_the_offline_hermes_command() {
    #[derive(serde::Deserialize)]
    struct Case {
        args: Vec<String>,
        exit: i32,
        stdout: String,
        stderr: String,
    }
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../crates/channels/hermes/whatsapp_business_cli.json"
    ))
    .unwrap();
    assert_eq!(cases.len(), 5);
    for case in &cases {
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
            brand_oracle::apply_str(&case.stderr),
            "{:?}",
            case.args
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            brand_oracle::apply_str(&case.stdout),
            "{:?}",
            case.args
        );
        assert_eq!(output.status.code(), Some(case.exit), "{:?}", case.args);
        assert!(!profile.exists(), "do not start setup without a terminal");
    }
}

#[test]
fn hermes_standalone_commands_resolve_existing_profiles_only() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let work = root.join("profiles/work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(
        work.join("config.yaml"),
        "platforms:\n  webhook:\n    enabled: true\n",
    )
    .unwrap();
    std::fs::write(
        work.join("webhook_subscriptions.json"),
        r#"{"only-work":{"deliver":"log"}}"#,
    )
    .unwrap();
    let run = |flags: &[&str], args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .env_clear()
            .env("HOME", root)
            .env("HERMES_HOME", root)
            .args(flags)
            .args(args)
            .output()
            .unwrap()
    };
    for args in [&["webhook", "list"][..], &["whatsapp"], &["whatsapp-cloud"]] {
        let invalid = run(&["-p", "Work Bot"], args);
        assert_eq!(invalid.status.code(), Some(2));
        let error = String::from_utf8(invalid.stderr).unwrap();
        assert!(error.contains("'Work Bot' is not a valid profile name"));
        assert!(error.contains("hermes profile list"));
    }
    let folded = root.join("profiles/strasse");
    std::fs::create_dir(&folded).unwrap();
    std::fs::copy(work.join("config.yaml"), folded.join("config.yaml")).unwrap();
    assert!(
        run(&["-p", "Straße"], &["webhook", "list"])
            .status
            .success()
    );
    for flags in [&["-p", "Work"][..], &[]] {
        std::fs::write(
            root.join("active_profile"),
            if flags.is_empty() { "work" } else { "missing" },
        )
        .unwrap();
        let list = run(flags, &["webhook", "list"]);
        assert!(list.status.success(), "{list:?}");
        assert!(
            String::from_utf8_lossy(&list.stdout).contains("only-work"),
            "{list:?}"
        );
        for args in [&["whatsapp"][..], &["whatsapp-cloud"]] {
            let setup = run(flags, args);
            assert!(
                String::from_utf8_lossy(&setup.stderr).contains("requires an interactive terminal"),
                "{setup:?}"
            );
        }
    }
    for args in [&["whatsapp"][..], &["whatsapp-cloud"], &["webhook", "list"]] {
        let result = run(&["--profile", "missing"], args);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("Profile 'missing' does not exist.")
        );
        assert!(!root.join("profiles/missing").exists());
    }
}

#[test]
fn hermes_standalone_commands_use_suffix_and_resolve_parent_components() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".hermes-stage");
    let profile = root.join("profiles/work");
    std::fs::create_dir_all(&profile).unwrap();
    for (path, label) in [(&profile, "named"), (&root, "main")] {
        std::fs::write(
            path.join("config.yaml"),
            "platforms:\n  webhook:\n    enabled: true\n",
        )
        .unwrap();
        std::fs::write(
            path.join("webhook_subscriptions.json"),
            format!(r#"{{"{label}":{{"deliver":"log"}}}}"#),
        )
        .unwrap();
    }
    for (path, name, label) in [
        (None, "work", "named"),
        (Some(root.join("profiles/x/../work")), "default", "main"),
        (Some(profile.join("sub/..")), "work", "named"),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
        cmd.env_clear()
            .env("HOME", home.path())
            .env("HERMES_DATA_DIR_SUFFIX", "-stage")
            .args(["-p", name]);
        if let Some(path) = path {
            cmd.env("HERMES_HOME", path);
        }
        let result = cmd.args(["webhook", "list"]).output().unwrap();
        assert!(
            result.status.success() && String::from_utf8_lossy(&result.stdout).contains(label),
            "{result:?}"
        );
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn disk_fault_home() -> tempfile::TempDir {
    use std::fs;

    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("hermes");
    fs::create_dir(&home).unwrap();
    let interposer = folder.path().join("disk_full.so");
    let source = folder.path().join("disk_full.c");
    fs::write(&source, include_bytes!("fixtures/disk_full.c")).unwrap();
    let compile = Command::new("cc")
        .args(["-Wall", "-Werror", "-shared", "-fPIC", "-o"])
        .arg(&interposer)
        .arg(source)
        .arg("-ldl")
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    folder
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn disk_fault_command(folder: &std::path::Path, mode: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
    command
        .env_clear()
        .env("HERMES_HOME", folder.join("hermes"))
        .env("HOME", folder)
        .env("LD_PRELOAD", folder.join("disk_full.so"))
        .env("FERRMES_TEST_DISK_MODE", mode);
    command
}

// DISK-002 and DISK-004: a quota refusal clears the root reserve and reports the selected profile.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn disk_watchdog_cli_recovers_a_quota_refusal() {
    use std::fs;

    let folder = disk_fault_home();
    let home = folder.path().join("hermes");
    let run = |args: &[&str]| {
        disk_fault_command(folder.path(), "probe")
            .args(args)
            .output()
            .unwrap()
    };
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("gateway/hermes/disk-watchdog.json")).unwrap();
    let reserve = home.join(".disk_reserve");
    ferrmes_storage::disk_space::Reserve::at(&home).ensure(1);
    assert!(reserve.exists());
    let first = run(&["--version"]);
    assert!(first.status.success());
    assert_eq!(
        String::from_utf8_lossy(&first.stderr),
        brand_oracle::apply_str(expected["command"]["stderr"].as_str().unwrap())
            .replace("<home>", "~/hermes")
    );
    assert!(!reserve.exists());
    let second = run(&["--version"]);
    assert!(second.status.success() && second.stderr.is_empty());
    assert_eq!(home.read_dir().unwrap().count(), 0);

    let profile = home.join("profiles/work");
    fs::create_dir_all(&profile).unwrap();
    fs::write(profile.join("config.yaml"), "{}\n").unwrap();
    for args in [
        vec!["-p", "work", "webhook", "--help"],
        vec!["webhook", "--help"],
    ] {
        if args[0] == "webhook" {
            fs::write(home.join("active_profile"), "work\n").unwrap();
        }
        ferrmes_storage::disk_space::Reserve::at(&home).ensure(1);
        let output = run(&args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.starts_with("Warning: The disk holding ~/hermes/profiles/work is full."),
            "{stderr}"
        );
        assert!(
            stderr.contains("`hermes -p work worktree prune --emergency`"),
            "{stderr}"
        );
        assert!(!reserve.exists());
    }
}

// DISK-005: a failed write reports the full disk and leaves no partial update.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn disk_watchdog_cli_reports_failed_writes() {
    use std::{fs, io::Write as _, process::Stdio};

    let folder = disk_fault_home();
    let home = folder.path().join("hermes");
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("gateway/hermes/disk-watchdog.json")).unwrap();
    fs::write(
        home.join("config.yaml"),
        "platforms: {webhook: {enabled: true}}\n",
    )
    .unwrap();
    let write = disk_fault_command(folder.path(), "publish")
        .args(["webhook", "subscribe", "status"])
        .output()
        .unwrap();
    assert_eq!(write.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&write.stderr),
        brand_oracle::apply_str(expected["command"]["write_error"].as_str().unwrap())
            .replace("<home>", home.to_str().unwrap())
    );
    assert_eq!(write.stdout, b"" as &[u8]);
    assert!(!home.join("webhook_subscriptions.json").exists());

    let mut terminal = Command::new("script")
        .args([
            "-qec",
            "exec \"$FERRMES_TEST_BINARY\" whatsapp",
            "/dev/null",
        ])
        .env_clear()
        .env("FERRMES_TEST_BINARY", env!("CARGO_BIN_EXE_ferrmes"))
        .env("HERMES_HOME", &home)
        .env("HOME", folder.path())
        .env("LD_PRELOAD", folder.path().join("disk_full.so"))
        .env("FERRMES_TEST_DISK_MODE", "publish")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    terminal.stdin.take().unwrap().write_all(b"2\n").unwrap();
    let failed = terminal.wait_with_output().unwrap();
    let screen = String::from_utf8_lossy(&failed.stdout);
    assert_eq!(failed.status.code(), Some(1), "{screen}");
    assert_eq!(
        screen
            .matches("Error: The disk holding ~/hermes is full.")
            .count(),
        1,
        "{screen}"
    );
    assert!(!home.join(".env").exists());
}

/// Decision ferrmes-iwu: an option of Hermes that is not ported is refused, and never without effect.
#[test]
fn doctor_refuses_the_options_that_it_does_not_have_yet() {
    for (arguments, option) in [
        (&["--live"] as &[_], "--live"),
        (&["--fix", "--ack", "a-warning"], "--ack"),
    ] {
        let home = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .arg("doctor")
            .args(arguments)
            .env("HERMES_HOME", home.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(
            text.contains(&format!("ferrmes cannot do `doctor {option}` yet.")),
            "{text}"
        );
        assert_eq!(home.path().read_dir().unwrap().count(), 0);
    }
}

/// Intent: a fault of pull request 46. A command ended without its last log lines when the disk was slow.
#[test]
fn a_command_waits_for_its_log_before_it_ends() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("state.db"), "not a database ".repeat(100)).unwrap();
    std::fs::create_dir(home.path().join("logs")).unwrap();
    // A full pipe takes no line, as a disk that is busy.
    let log = home.path().join("logs/errors.log");
    mkfifoat(CWD, &log, Mode::RUSR | Mode::WUSR).unwrap();
    let mut log = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
        .open(log)
        .unwrap();
    while log.write(&[b'.'; 4096]).is_ok() {}

    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .args(["sessions", "repair"])
        .env("HERMES_HOME", home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let last = BufReader::new(command.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        .find(|line| line.contains("--output recovered-state.db"));
    assert!(last.is_some());
    // The command has written its last text. A command that does not wait for the log ends in this time.
    thread::sleep(Duration::from_millis(200));
    let mut lines = Vec::new();
    while command.try_wait().unwrap().is_none() {
        log.read_to_end(&mut lines).unwrap_err();
        thread::yield_now();
    }
    log.read_to_end(&mut lines).unwrap_err();
    let lines = String::from_utf8(lines).unwrap();
    let lines = lines.trim_start_matches('.');
    assert!(lines.contains("state.db repair skipped"), "{lines}");
}
