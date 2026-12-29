//! A local install asks the running gateway to register the newly enabled plugin.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustix::process::Signal;
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::{
    kit::{A_MOMENT, Gateway, Model, program, soon},
    python_runtime::{QUIET_WINDOW, marker, reference, start, write},
};

const STARTUP_HOOK: &str = "name: sample\nevents: [gateway:startup]\n";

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

fn repository(name: &str, python: &str) -> TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    fs::write(repo.path().join("plugin.yaml"), format!("name: {name}\n")).unwrap();
    fs::write(repo.path().join("__init__.py"), python).unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "Fixture"]);
    repo
}

fn install(home: &Path, repo: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program());
    command
        .args(["plugins", "install"])
        .arg(format!("file://{}", repo.display()))
        .arg("--enable")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.parent().unwrap())
        .env("HERMES_HOME", home)
        .env("TMPDIR", home.parent().unwrap())
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .kill_on_drop(true);
    command
}

#[tokio::test]
async fn installing_with_enable_activates_the_live_gateway() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let repo = repository(
        "live-demo",
        r"
from pathlib import Path
from hermes_constants import get_hermes_home
def register(ctx):
    (Path(get_hermes_home()) / 'registered-during-install').write_text(ctx.plugin_id)
",
    );
    let home = gateway.home();
    let marker = home.join("registered-during-install");
    assert!(!marker.exists());
    let output = soon(install(home, repo.path()).output()).await.unwrap();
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

/// Installs a plugin while a hook or a plugin in `files` waits for the file `release`. With `holds_the_answer`, the gateway cannot
/// answer the installation before that.
async fn installs_while_it_waits(case: &str, files: &[(&str, &str)], holds_the_answer: bool) {
    let mut gateway = start(files);
    marker(&gateway, "waiting").await;
    let home = gateway.home().to_owned();
    let repo = repository(
        "new",
        "from hermes_constants import get_hermes_home\ndef register(ctx):\n    (get_hermes_home() / 'loaded').touch()\n",
    );
    let command = tokio::spawn(install(&home, repo.path()).output());
    if holds_the_answer {
        soon(async {
            // The command enables the plugin right before it asks the gateway.
            while !fs::read_to_string(home.join("config.yaml"))
                .is_ok_and(|text| text.contains("[new, sample]"))
            {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        tokio::time::sleep(QUIET_WINDOW).await;
        assert!(!command.is_finished(), "{case}");
        write(&home, "release", "");
    }
    let output = soon(command).await.unwrap().unwrap();
    let loaded_when_it_ends = home.join("loaded").exists();
    write(&home, "release", "");
    gateway.wait_for_the_start().await;
    let text = String::from_utf8(output.stdout).unwrap();
    let (_, last_lines) = text.split_once("╯\n\n").expect(&text);
    assert_eq!(
        json!({
            "exit": output.status.code(),
            "last_lines": last_lines.lines().collect::<Vec<_>>(),
            "loaded_when_it_ends": loaded_when_it_ends,
            "loaded_later": home.join("loaded").exists(),
        }),
        reference()["installation"][case]
    );
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code(), Some(1));
}

#[tokio::test]
async fn installing_while_a_hook_handles_the_start_loads_the_plugin() {
    let hook = r"
import asyncio
from hermes_constants import get_hermes_home
home = get_hermes_home()
async def handle(event, context):
    (home / 'waiting').touch()
    while not (home / 'release').exists():
        await asyncio.sleep(0.02)
";
    let files = [
        ("hooks/sample/HOOK.yaml", STARTUP_HOOK),
        ("hooks/sample/handler.py", hook),
    ];
    installs_while_it_waits("during_the_startup_event", &files, false).await;
}

#[tokio::test]
async fn installing_while_a_hook_is_imported_waits_for_it() {
    let hook = r"
import time
from hermes_constants import get_hermes_home
home = get_hermes_home()
(home / 'waiting').touch()
while not (home / 'release').exists():
    time.sleep(0.02)
async def handle(event, context):
    pass
";
    let files = [
        ("hooks/sample/HOOK.yaml", STARTUP_HOOK),
        ("hooks/sample/handler.py", hook),
    ];
    installs_while_it_waits("during_a_hook_import", &files, true).await;
}

#[tokio::test]
async fn installing_while_the_first_plugins_load_does_not_wait() {
    let plugin = r"
import time
from hermes_constants import get_hermes_home
home = get_hermes_home()
def register(ctx):
    (home / 'waiting').touch()
    while not (home / 'release').exists():
        time.sleep(0.02)
";
    let files = [
        ("plugins/sample/plugin.yaml", "name: sample\n"),
        ("plugins/sample/__init__.py", plugin),
    ];
    installs_while_it_waits("during_the_first_load", &files, false).await;
}

/// The records of this program folder in a home. `install_key` in `pm/paths.py` of Hermes says how the folder gets its name.
fn records() -> PathBuf {
    let root = program().ancestors().nth(3).unwrap();
    let digest = Sha256::digest(root.canonicalize().unwrap().as_os_str().as_encoded_bytes());
    let key: String = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Path::new("installs").join(key)
}

/// A home with a plugin that this program began to install, and the journal of that installation. `target` is its folder
/// in the journal.
fn stopped_installation(target: &str) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap().join("home");
    let plugins = home.join("plugins");
    fs::create_dir_all(plugins.join("partial")).unwrap();
    fs::create_dir_all(home.join(records())).unwrap();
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
    fs::write(
        home.join(records()).join("publication.json"),
        journal.to_string(),
    )
    .unwrap();
    (folder, home)
}

/// Ticket ferrmes-1ca.20: the start of the gateway finishes what an installation of this program left, as in Hermes.
#[tokio::test]
async fn the_start_repairs_a_stopped_installation() {
    let (folder, home) = stopped_installation("plugins/partial");
    let process = crate::kit::command(&home).spawn().unwrap();
    let mut gateway = Gateway::of(folder, home.clone(), process);
    gateway.wait_for_the_start().await;
    let journal = records().join("publication.json");
    for removed in [
        "plugins/partial",
        "plugins/.install-metadata.json",
        journal.to_str().unwrap(),
    ] {
        assert!(!home.join(removed).exists(), "{removed}");
    }
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code(), Some(1));
}

/// Ticket ferrmes-1ca.20: a gateway that cannot finish an installation changes nothing, and names the folder to move away.
/// After that, it starts.
#[tokio::test]
async fn the_start_ends_when_it_cannot_repair_an_installation() {
    let (folder, home) = stopped_installation("outside");
    fs::create_dir(home.join("outside")).unwrap();
    let records = home.join(records());
    let output = soon(tokio::process::Command::from(crate::kit::command(&home)).output())
        .await
        .unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{error}");
    let advice = format!(
        "to start without the packages of the plugins, move the folder {} away\n",
        records.display()
    );
    assert!(error.ends_with(&advice), "{error}");
    assert!(home.join("plugins/partial").exists());
    assert!(records.join("publication.json").exists());

    fs::rename(&records, home.join("away")).unwrap();
    fs::write(
        home.join("plugins/partial/__init__.py"),
        "def register(ctx):\n    pass\n",
    )
    .unwrap();
    let process = crate::kit::command(&home).spawn().unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_start().await;
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code(), Some(1));
}
