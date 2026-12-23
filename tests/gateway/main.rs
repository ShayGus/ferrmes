//! The program around the Python side: the arguments, the signals, the end, and the functions that Rust answers.
//! `hermes.py` takes the place of Hermes. The comparison with the real one is in `test-kit/oracle/`.

use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use tempfile::TempDir;

/// A Hermes that says `python` where Rust should answer.
const TARGETS: &str = "
def is_known_platform(name):
    return 'python'

def is_dispatchable_target(target):
    return 'python'
";

/// Makes a folder with a `hermes` command, as `pip` makes it.
fn install() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, content: &str| {
        let file = folder.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    };
    let python = Command::new("python3")
        .args(["-c", "import sys; print(sys.executable, end='')"])
        .output()
        .unwrap();
    let python = String::from_utf8(python.stdout).unwrap();
    write(
        "bin/hermes",
        &format!("#!{python}\n{}", include_str!("hermes.py")),
    );
    let program = folder.path().join("bin/hermes");
    fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    write("lib/hermes_bootstrap.py", "");
    write("lib/gateway/webhook_targets.py", TARGETS);
    write("lib/hermes_cli/left_core_migration.py", "LEFT_CORE = ()");
    folder
}

fn gateway(hermes: &Path, work: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
    command
        .args(["--profile", "default", "gateway", "run", work])
        .env("PATH", hermes.join("bin"))
        .env("PYTHONPATH", hermes.join("lib"));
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
    assert_eq!(output.stdout, b"True True\n");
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
