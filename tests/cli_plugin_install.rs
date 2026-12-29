#![cfg(target_os = "linux")]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};

use ferrmes_program_folder::{Programs, make};
use rustix::process::{Pid, Signal, kill_process};
use tempfile::tempdir;

fn program() -> &'static Path {
    static PROGRAM: LazyLock<PathBuf> = LazyLock::new(|| {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugin-install-program");
        make(
            &folder,
            Programs {
                ferrmes: env!("CARGO_BIN_EXE_ferrmes").as_ref(),
                python: env!("CARGO_BIN_EXE_ferrmes-python").as_ref(),
            },
        )
        .unwrap()
        .hermes()
    });
    &PROGRAM
}

fn run(program: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .args(["plugins", "install"])
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("HERMES_HOME", home)
        .env("COLUMNS", "240")
        .env("TERM", "dumb")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn install_needs_the_program_folder() {
    let home = tempdir().unwrap();
    let output = run(
        Path::new(env!("CARGO_BIN_EXE_ferrmes")),
        home.path(),
        &["file:///not-a-plugin"],
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.starts_with("ferrmes: this program is not in a folder with the Python of ferrmes"),
        "{error}"
    );
    assert!(!home.path().join("plugins").exists());
}

/// Intent: ferrmes-1ca.20 (Hermes parity). A background `plugins install` started with `SIGINT` ignored
/// keeps ignoring `SIGINT` instead of installing Python's default `KeyboardInterrupt` handler.
#[test]
fn install_ignores_ctrl_c_when_sigint_is_ignored() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let repo = dir.path().join("repo");
    let bin = dir.path().join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&bin).unwrap();

    let git_status = |args: &[&str]| {
        let status = Command::new("/usr/bin/git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .env_clear()
            .env("HOME", dir.path())
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    };
    git_status(&["init", "-q"]);
    fs::write(repo.join("plugin.yaml"), "name: demo\nversion: 1\n").unwrap();
    git_status(&["add", "."]);
    git_status(&["commit", "-qm", "Fixture"]);

    let git_stub = bin.join("git");
    fs::write(
        &git_stub,
        concat!(
            "#!/bin/sh\n",
            "case \" $* \" in\n",
            "  *\" clone \"*)\n",
            "    : > \"$HERMES_HOME/cloning\"\n",
            "    while [ ! -e \"$HERMES_HOME/continue\" ]; do /bin/sleep 0.02; done\n",
            "    ;;\n",
            "esac\n",
            "exec /usr/bin/git \"$@\"\n",
        ),
    )
    .unwrap();
    fs::set_permissions(&git_stub, fs::Permissions::from_mode(0o755)).unwrap();

    let mut child = Command::new("/bin/sh")
        .args(["-c", "trap '' INT; exec \"$@\"", "_"])
        .arg(program())
        .args([
            "plugins",
            "install",
            &format!("file://{}", repo.display()),
            "--no-enable",
        ])
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", dir.path())
        .env("HERMES_HOME", &home)
        .env("COLUMNS", "240")
        .env("TERM", "dumb")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(30);
    while !home.join("cloning").exists() {
        assert!(Instant::now() < deadline, "git clone stub did not start");
        assert!(child.try_wait().unwrap().is_none(), "child exited early");
        thread::sleep(Duration::from_millis(10));
    }
    let pid = Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
    kill_process(pid, Signal::INT).unwrap();
    thread::sleep(Duration::from_millis(100));
    fs::write(home.join("continue"), "").unwrap();

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "expected exit 0 with SIGINT ignored, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert_eq!(stderr, "");
    assert!(home.join("plugins/demo/plugin.yaml").is_file());
}

/// The cases and the answers of Hermes are in `crates/plugins/tests/hermes`.
#[test]
fn installs_like_hermes() {
    let driver = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-kit/plugin_install_oracle.py");
    let output = Command::new(program().with_file_name("python"))
        .args([
            driver.as_os_str(),
            "ferrmes".as_ref(),
            program().as_os_str(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    print!("{}", String::from_utf8_lossy(&output.stdout));
}
