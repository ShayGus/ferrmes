//! A local install asks the running gateway to register the newly enabled plugin.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustix::process::Signal;
use serde_json::json;

use crate::kit::{Gateway, Model, program, soon};

const JOURNAL: &str = "installs/0123456789abcdef/publication.json";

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
        .env("HOME", repo)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[tokio::test]
async fn installing_with_enable_activates_the_live_gateway() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    fs::write(repo.path().join("plugin.yaml"), "name: live-demo\n").unwrap();
    fs::write(repo.path().join("__init__.py"), "from pathlib import Path\nfrom hermes_constants import get_hermes_home\ndef register(ctx):\n    (Path(get_hermes_home()) / 'registered-during-install').write_text(ctx.plugin_id)\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "Fixture"]);
    let home = gateway.home();
    let marker = home.join("registered-during-install");
    assert!(!marker.exists());
    let source = format!("file://{}", repo.path().display());
    let output = soon(
        tokio::process::Command::new(program())
            .args(["plugins", "install", &source, "--enable"])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home.parent().unwrap())
            .env("HERMES_HOME", home)
            .env("TMPDIR", home.parent().unwrap())
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text.contains("Plugin live-demo enabled."), "{text}");
    assert!(
        text.contains(
            "Gateway reloaded plugins; nothing of this plugin needs a session or restart."
        ),
        "{text}"
    );
    assert_eq!(fs::read_to_string(&marker).unwrap(), "live-demo");
    assert!(
        fs::read_to_string(home.join("config.yaml"))
            .unwrap()
            .contains("    - live-demo\n")
    );
    println!(
        "{text}\nRunning gateway registered {}",
        fs::read_to_string(marker).unwrap()
    );
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code(), Some(1));
}

/// A home with a plugin that Hermes began to install, and the journal of that installation. `target` is its folder in the
/// journal.
fn stopped_installation(target: &str) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap().join("home");
    let plugins = home.join("plugins");
    fs::create_dir_all(plugins.join("partial")).unwrap();
    fs::create_dir_all(home.join("installs/0123456789abcdef")).unwrap();
    fs::write(home.join("config.yaml"), "plugins: {enabled: [partial]}\n").unwrap();
    fs::write(plugins.join("partial/plugin.yaml"), "name: partial\n").unwrap();
    fs::write(
        plugins.join("partial/__init__.py"),
        "raise AssertionError('a plugin of a stopped installation was loaded')\n",
    )
    .unwrap();
    fs::write(plugins.join(".install-metadata.json"), "{}").unwrap();
    let journal = json!({
        "kind": "plugin", "target": home.join(target),
        "backup": plugins.join(".previous-0123456789abcdef0123456789abcdef"),
        "metadata": plugins.join(".install-metadata.json"), "target_existed": false,
        "facts_before": null, "metadata_before": null, "metadata_after": "e30=",
    });
    fs::write(home.join(JOURNAL), journal.to_string()).unwrap();
    (folder, home)
}

#[tokio::test]
async fn the_start_repairs_a_stopped_installation() {
    let (folder, home) = stopped_installation("plugins/partial");
    let process = crate::kit::command(&home).spawn().unwrap();
    let mut gateway = Gateway::of(folder, home.clone(), process);
    gateway.wait_for_the_start().await;
    for removed in ["plugins/partial", "plugins/.install-metadata.json", JOURNAL] {
        assert!(!home.join(removed).exists(), "{removed}");
    }
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code(), Some(1));
}

#[tokio::test]
async fn the_start_ends_when_it_cannot_repair_an_installation() {
    let (_folder, home) = stopped_installation("outside");
    fs::create_dir(home.join("outside")).unwrap();
    let output = soon(tokio::process::Command::from(crate::kit::command(&home)).output())
        .await
        .unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{error}");
    assert!(error.contains("run `hermes pm repair`"), "{error}");
    assert!(home.join("plugins/partial").exists());
    assert!(home.join(JOURNAL).exists());
}
