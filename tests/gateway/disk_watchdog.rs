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

// WD-001 and WD-005 in ferrmes-7th.12.2.1: the real CLI must arm before it reads its config.
#[tokio::test]
async fn disk_watchdog_parked_start_exits_and_records_the_reason() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    mkfifoat(CWD, home.join("config.yaml"), Mode::RUSR | Mode::WUSR).unwrap();
    let process = command(&home)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "5")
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
    let process = command(&home)
        .env("HERMES_STARTUP_WATCHDOG_TIMEOUT_S", "nan")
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
}
