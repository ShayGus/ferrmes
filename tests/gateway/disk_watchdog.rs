use std::{collections::HashSet, fs, time::Duration};

use rustix::fs::{CWD, Mode, mkfifoat};
use serde_json::Value;

use super::kit::{A_MOMENT, Gateway, Model, command};

fn answers() -> Value {
    serde_json::from_str(include_str!("hermes/disk-watchdog.json")).unwrap()
}

// DISK-001 and DISK-003 in ferrmes-7th.25.1: the gateway arms real bytes on its first housekeeping tick.
#[tokio::test]
async fn disk_watchdog_gateway_arms_the_root_reserve() {
    let model = Model::start([]).await;
    let gateway = Gateway::start_with(&model, "home", "runtime: {disk_reserve_mb: 1}\n", &[]).await;
    let reserve = gateway.home().join(".disk_reserve");
    let expected = answers();
    let size = expected["reserve"]["bytes"].as_u64().unwrap();
    let arming = async {
        loop {
            if fs::metadata(&reserve).is_ok_and(|info| info.len() == size) {
                break;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(3), arming)
        .await
        .expect("the first housekeeping tick must write .disk_reserve");
    let held = fs::read(reserve).unwrap();
    assert_eq!(held.len() as u64, size);
    assert_eq!(
        held[..4096].iter().collect::<HashSet<_>>().len() > 64,
        expected["reserve"]["varied"]
    );
}

// DISK-003 and the administrator-override decision: the managed zero removes a root's existing reserve.
#[tokio::test]
async fn disk_watchdog_managed_zero_disables_the_root_reserve() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let managed = folder.path().join("managed");
    fs::create_dir(&home).unwrap();
    fs::create_dir(&managed).unwrap();
    fs::write(home.join("config.yaml"), "runtime: {disk_reserve_mb: 1}\n").unwrap();
    fs::write(
        managed.join("config.yaml"),
        "runtime: {disk_reserve_mb: 0}\ngateway: {startup_watchdog_timeout_seconds: soon}\n",
    )
    .unwrap();
    let reserve = home.join(".disk_reserve");
    ferrmes_storage::disk_space::Reserve::at(&home).ensure(1);
    assert!(reserve.exists());
    let process = command(&home)
        .env("HERMES_MANAGED_DIR", &managed)
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    gateway.wait_for_the_socket().await;
    let expected = answers()["reserve"]["managed_off_exists"]
        .as_bool()
        .unwrap();
    let observed = async {
        loop {
            if reserve.exists() == expected {
                return;
            }
            tokio::time::sleep(A_MOMENT).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(3), observed)
        .await
        .expect("the first housekeeping tick must remove the reserve");
    gateway.send_signal(rustix::process::Signal::TERM);
    gateway.wait().await;
    let log = fs::read_to_string(gateway.home().join("logs/agent.log")).unwrap();
    let warning = answers()["watchdog_log"]["bad_timeout"]
        .as_str()
        .unwrap()
        .strip_prefix("WARNING ")
        .unwrap()
        .to_owned();
    assert!(log.contains(&warning), "{log}");
}

#[cfg(target_os = "linux")]
fn disk_fault_library(folder: &std::path::Path) -> std::path::PathBuf {
    let library = folder.join("disk_full.so");
    let compiled = std::process::Command::new("cc")
        .args(["-Wall", "-Werror", "-shared", "-fPIC", "-o"])
        .arg(&library)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/disk_full.c"
        ))
        .arg("-ldl")
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    library
}

// DISK-002: a failed gateway publication must report the CLI disk notice, not a raw I/O error.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn disk_watchdog_gateway_reports_a_full_disk_when_it_cannot_publish_its_pid() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    let library = disk_fault_library(folder.path());
    let stderr = folder.path().join("stderr");
    let process = command(&home)
        .env("LD_PRELOAD", &library)
        .env("FERRMES_TEST_DISK_MODE", "gateway-pid")
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let status = tokio::time::timeout(Duration::from_secs(10), gateway.wait())
        .await
        .expect("the gateway did not report the failed PID write");
    assert_eq!(status.code(), Some(1));
    let expected = answers()["command"]["write_error"]
        .as_str()
        .unwrap()
        .replace("<home>", gateway.home().to_str().unwrap());
    assert_eq!(fs::read_to_string(stderr).unwrap(), expected);
}

// DISK-002: SQLite's journal can hit a full disk during open even when the startup probe succeeded.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn disk_watchdog_releases_the_reserve_when_opening_state_db_fills_the_disk() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    let library = disk_fault_library(folder.path());
    let reserve = home.join(".disk_reserve");
    ferrmes_storage::disk_space::Reserve::at(&home).ensure(1);
    assert!(reserve.exists());
    let process = command(&home)
        .env("LD_PRELOAD", &library)
        .env("FERRMES_TEST_DISK_MODE", "sqlite-journal")
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let status = tokio::time::timeout(Duration::from_secs(10), gateway.wait())
        .await
        .expect("the gateway did not report the failed database open");
    assert_eq!(status.code(), Some(1));
    assert_eq!(reserve.exists(), answers()["store"]["reserve_exists"]);
}

// WD-001: the sticky-profile read can block before a configuration file is opened.
#[tokio::test]
async fn disk_watchdog_arms_before_reading_the_active_profile() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    mkfifoat(CWD, home.join("active_profile"), Mode::RUSR | Mode::WUSR).unwrap();
    // The kit names the default explicitly; this invocation must follow the sticky-profile path.
    let process = std::process::Command::new(env!("CARGO_BIN_EXE_ferrmes"))
        .args(["gateway", "run", "--quiet"])
        .env_clear()
        .env("HOME", folder.path())
        .env("HERMES_HOME", &home)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "nan")
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let ended = tokio::time::timeout(Duration::from_secs(13), gateway.wait())
        .await
        .expect("a sticky-profile read blocked the watchdog from arming");
    assert_eq!(
        i64::from(ended.code().unwrap()),
        answers()["watchdog"]["exit"]
    );
}

// WD-001 and WD-005 in ferrmes-7th.12.2.1: the real CLI must arm before it reads its config.
#[tokio::test]
async fn disk_watchdog_parked_start_exits_and_records_the_reason() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    mkfifoat(CWD, home.join("config.yaml"), Mode::RUSR | Mode::WUSR).unwrap();
    let stderr = folder.path().join("stderr");
    let process = command(&home)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "5")
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let exited = tokio::time::timeout(Duration::from_secs(43), gateway.wait())
        .await
        .expect("the parked gateway did not exit after the 30-second floor");
    let expected = answers();
    assert_eq!(
        i64::from(exited.code().unwrap()),
        expected["watchdog"]["exit"]
    );
    let early = fs::read_to_string(stderr).unwrap();
    let reason = expected["watchdog_log"]["hang"]
        .as_str()
        .unwrap()
        .split_once(": ")
        .unwrap()
        .1
        .split_once("within ")
        .unwrap()
        .0;
    assert_eq!(early.matches(reason).count(), 1, "{early}");
    let dump =
        fs::read_to_string(gateway.home().join("logs/gateway-startup-watchdog.log")).unwrap();
    let record: Value = serde_json::from_str(dump.lines().next().unwrap()).unwrap();
    let native_threads = dump
        .lines()
        .filter(|line| line.starts_with("Thread "))
        .count();
    assert!(native_threads > 1 && dump.contains("  0x"), "{dump}");
    for key in ["tag", "exit_code", "extensions"] {
        assert_eq!(record[key], expected["watchdog"]["record"][key], "{key}");
    }
    assert_eq!(record["timeout_s"], expected["timeouts"]["5"]);
    let ledger: Value = serde_json::from_slice(
        &fs::read(gateway.home().join("state/gateway.lifecycle.json")).unwrap(),
    )
    .unwrap();
    for key in ["exit_reason", "exit_code", "phase"] {
        assert_eq!(ledger[key], expected["watchdog"]["ledger"][key], "{key}");
    }
}

// WD-005: a blocked dump destination cannot hold the process past the forensic time limit.
#[tokio::test]
async fn disk_watchdog_escort_ends_a_blocked_dump() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let logs = home.join("logs");
    fs::create_dir_all(&logs).unwrap();
    let mode = Mode::RUSR | Mode::WUSR;
    mkfifoat(CWD, home.join("config.yaml"), mode).unwrap();
    mkfifoat(CWD, logs.join("gateway-startup-watchdog.log"), mode).unwrap();
    let stderr = folder.path().join("stderr");
    let process = command(&home)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "nan")
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let exited = tokio::time::timeout(Duration::from_secs(15), gateway.wait())
        .await
        .expect("the blocked dump prevented the escort from ending startup");
    assert_eq!(
        i64::from(exited.code().unwrap()),
        answers()["watchdog"]["exit"]
    );
    assert!(!gateway.home().join("state/gateway.lifecycle.json").exists());
    assert!(!fs::read_to_string(stderr).unwrap().contains("Thread "));
}

// WD-005: an unwritable file dump still permits stderr diagnostics and a lifecycle record.
#[tokio::test]
async fn disk_watchdog_reports_a_hang_when_the_dump_cannot_be_written() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let profile = home.join("profiles/work");
    fs::create_dir_all(&profile).unwrap();
    let dump = home.join("logs/gateway-startup-watchdog.log");
    fs::create_dir_all(&dump).unwrap();
    mkfifoat(CWD, home.join("config.yaml"), Mode::RUSR | Mode::WUSR).unwrap();
    let stderr = folder.path().join("stderr");
    let process = command(&home)
        .env("HERMES_HOME", &profile)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "nan")
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let mut gateway = Gateway::of(folder, home, process);
    let exited = tokio::time::timeout(Duration::from_secs(12), gateway.wait())
        .await
        .expect("the failed file dump prevented the watchdog from ending startup");
    assert_eq!(
        i64::from(exited.code().unwrap()),
        answers()["watchdog"]["exit"]
    );
    assert!(fs::read_to_string(stderr).unwrap().contains("Thread "));
    assert!(!profile.join("logs/gateway-startup-watchdog.log").exists());
    assert!(!profile.join("state/gateway.lifecycle.json").exists());
    let ledger: Value = serde_json::from_slice(
        &fs::read(gateway.home().join("state/gateway.lifecycle.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        ledger["exit_reason"],
        answers()["watchdog"]["ledger"]["exit_reason"]
    );
}
