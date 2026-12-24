//! The program around the Python side: the arguments, the signals, the end, and the functions that Rust answers.
//! `hermes.py` takes the place of Hermes. The comparison with the real one is in `test-kit/oracle/`.

use std::{
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader},
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use tempfile::TempDir;

/// A module of Hermes v1.0.8.
const TARGETS: &str = include_str!("webhook_targets.py");

/// Makes an environment of Python with a `hermes` command, as `pip` makes it.
fn install() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let made = Command::new("python3")
        .args(["-m", "venv", "--without-pip"])
        .arg(folder.path())
        .status()
        .unwrap();
    assert!(made.success());
    let write = |name: &str, content: &str| {
        let file = folder.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    };
    let python = folder.path().join("bin/python3");
    write(
        "bin/hermes",
        &format!("#!{}\n{}", python.display(), include_str!("hermes.py")),
    );
    let program = folder.path().join("bin/hermes");
    fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    write("lib/hermes_bootstrap.py", "");
    write("lib/gateway/webhook_targets.py", TARGETS);
    write("lib/hermes_cli/left_core_migration.py", "LEFT_CORE = ()");
    write(
        "lib/hermes_cli/gateway.py",
        "def run_gateway(*_, **named): print('Hermes got', named)",
    );
    folder
}

fn command(program: impl AsRef<OsStr>, hermes: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("PATH", hermes.join("bin"))
        .env("PYTHONPATH", hermes.join("lib"));
    command
}

fn gateway(hermes: &Path, work: &str) -> Command {
    let mut command = command(env!("CARGO_BIN_EXE_ferrmes"), hermes);
    command.args(["--profile", "default", "gateway", "run", work]);
    command
}

fn run(work: &str) -> Output {
    let hermes = install();
    gateway(hermes.path(), work).output().unwrap()
}

/// A gateway that waits for a signal, its lines, and the number of the Python process.
fn waiting(hermes: &Path) -> (Child, impl Iterator<Item = String> + use<>, Pid) {
    let mut process = gateway(hermes, "wait")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(process.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap);
    let ready = lines.next().unwrap();
    let python = ready.strip_prefix("ready ").unwrap().parse().unwrap();
    (process, lines, Pid::from_raw(python).unwrap())
}

fn pid(process: &Child) -> Pid {
    Pid::from_raw(process.id().try_into().unwrap()).unwrap()
}

#[test]
fn the_end_of_hermes_is_the_end_of_the_gateway() {
    let output = run("end");
    assert_eq!(output.stdout, b"a line of Hermes\n");
    assert_eq!(output.stderr, b"");
    assert_eq!(output.status.code(), Some(75));
    let output = run("die");
    assert_eq!(output.status.signal(), Some(Signal::KILL.as_raw()));
}

#[test]
fn rust_answers_its_functions() {
    let output = run("ask");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.stdout, b"Rust\n");
}

#[test]
fn python_answers_the_functions_of_another_version() {
    let hermes = install();
    let module = hermes.path().join("lib/gateway/webhook_targets.py");
    fs::write(module, format!("{TARGETS}# changed\n")).unwrap();
    let output = gateway(hermes.path(), "ask").output().unwrap();
    assert_eq!(output.stdout, b"Python\n");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("This Hermes is not v1.0.8"), "{text}");
}

/// The answer of a command of the installed Hermes.
fn ask_hermes(hermes: &Path, verb: &str, work: &str) -> String {
    let mut command = command(hermes.join("bin/hermes"), hermes);
    let output = command
        .args(["--profile", "default", "gateway", verb, work])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    String::from_utf8(output.stdout).unwrap()
}

fn swap(hermes: &Path, action: &str) -> String {
    let mut command = command(env!("CARGO_BIN_EXE_ferrmes"), hermes);
    let output = command.args(["swap", action]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn hermes_starts_ferrmes_until_the_swap_is_off() {
    let hermes = install();
    let hermes = hermes.path();
    let own = |verb, work| ask_hermes(hermes, verb, work);
    let before = own("run", "parent");
    assert!(swap(hermes, "status").contains("the gateway of Hermes"));
    assert!(swap(hermes, "on").contains("ferrmes swap off"));
    assert!(swap(hermes, "status").contains("the gateway of ferrmes"));
    // The second one is the gateway that ferrmes runs, and the first one is ferrmes.
    assert_eq!(own("run", "parent"), "ferrmes\n");
    assert_eq!(
        own("--quiet", "start"),
        "ferrmes got --profile default gateway run -v -v --force --no-supervise\n"
    );
    swap(hermes, "off");
    assert_eq!(own("run", "parent"), before);
    assert_eq!(
        own("--quiet", "start"),
        "Hermes got {'verbose': 2, 'force': True}\n"
    );
    let mut find = Command::new("find");
    let left = find.arg(hermes).args(["-name", "ferrmes*"]).output();
    assert_eq!(String::from_utf8_lossy(&left.unwrap().stdout), "");
    // A second time changes nothing.
    swap(hermes, "off");
}

#[test]
fn hermes_gets_the_signals() {
    let hermes = install();
    let (mut process, mut lines, _) = waiting(hermes.path());
    for signal in [Signal::USR1, Signal::TERM] {
        kill_process(pid(&process), signal).unwrap();
        let name = if signal == Signal::TERM {
            "SIGTERM"
        } else {
            "SIGUSR1"
        };
        assert_eq!(lines.next().unwrap(), format!("got {name}"));
    }
    assert_eq!(process.wait().unwrap().code(), Some(7));
}

#[test]
fn hermes_does_not_live_longer_than_the_gateway() {
    let hermes = install();
    let (mut process, mut lines, python) = waiting(hermes.path());
    process.kill().unwrap();
    process.wait().unwrap();
    // The output closes with the last process that has it.
    assert_eq!(lines.next(), None);
    let begin = Instant::now();
    while test_kill_process(python).is_ok() {
        assert!(begin.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_gateway_without_hermes_says_what_is_missing() {
    let empty = tempfile::tempdir().unwrap();
    let output = gateway(empty.path(), "end").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("Install Hermes v1.0.8"), "{text}");
}
