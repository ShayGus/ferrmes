#![cfg(target_os = "linux")]

use std::{
    fs,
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

fn git(repo: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(repo)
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
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn commit(repo: &Path) {
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "Fixture"]);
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

#[test]
fn dependency_refusal_leaves_an_existing_tree_and_selection_unchanged() {
    let home = tempdir().unwrap();
    let repo = tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    fs::write(repo.path().join("plugin.yaml"), "name: demo\n").unwrap();
    fs::write(repo.path().join("note.txt"), "published\n").unwrap();
    commit(repo.path());
    let source = format!("file://{}", repo.path().display());
    let output = run(program(), home.path(), &[&source, "--enable"]);
    assert!(output.status.success(), "{output:?}");
    let plugins = home.path().join("plugins");
    let note = plugins.join("demo/note.txt");
    let record = plugins.join(".install-metadata.json");
    let config = home.path().join("config.yaml");
    let before = (
        fs::read(&note).unwrap(),
        fs::read(&record).unwrap(),
        fs::read(&config).unwrap(),
    );
    fs::write(
        repo.path().join("pyproject.toml"),
        "[project]\nname = \"fixture\"\nversion = \"1.0\"\ndependencies = [\"invented-package==1.0\"]\n",
    )
    .unwrap();
    fs::write(repo.path().join("note.txt"), "rejected\n").unwrap();
    commit(repo.path());
    let output = run(
        program(),
        home.path(),
        &[&source, "--force", "--enable", "--yes-deps"],
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        text.contains("ferrmes cannot install the Python or Node packages of a plugin yet"),
        "{output:?}"
    );
    assert_eq!(
        (
            fs::read(note).unwrap(),
            fs::read(record).unwrap(),
            fs::read(config).unwrap()
        ),
        before
    );
    assert!(!plugins.join("demo/pyproject.toml").exists());
    println!("Replacement refused without changing the active tree, provenance or config:\n{text}");
}
