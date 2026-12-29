#![cfg(target_os = "linux")]

use std::{
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::LazyLock,
};

use ferrmes_program_folder::{Programs, make};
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
