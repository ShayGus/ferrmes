//! The commands that rewrite `state.db`, beside a gateway that runs.

use std::{fs, process::Command};

use super::kit::{Gateway, Model, output_of};

async fn run(gateway: &Gateway, arguments: &[&str]) -> (Option<i32>, String) {
    let user = gateway.home().parent().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
    command.args(arguments).env_clear().envs([
        ("HERMES_HOME", gateway.home()),
        ("HOME", user),
        ("TMPDIR", user),
    ]);
    output_of(command).await
}

/// DBF-017 of ferrmes-7th.19.1: `held_store_refusal` in `persistence/sqlite/_state/holders.py` of Hermes, for a real
/// gateway. The note about the gateway is that of `describe_host_gateway` in `gateway/host_topology.py`.
#[tokio::test]
async fn work_on_the_whole_file_waits_until_the_gateway_ends() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let store = gateway.home().join("state.db");
    let pid = gateway.process.id();
    // A command also copies its log into `state.db` at its end, as in Hermes. After this one the log of the start is
    // there, so the bytes of the file show whether a later command changed something.
    run(&gateway, &["sessions", "optimize"]).await;
    let before = fs::read(&store).unwrap();
    for arguments in [
        &["sessions", "optimize"] as &[_],
        &["sessions", "optimize-storage", "--yes"],
        &["sessions", "set-journal-mode", "delete"],
    ] {
        let (code, text) = run(&gateway, arguments).await;
        assert_eq!(code, Some(1), "{arguments:?}: {text}");
        assert!(
            text.contains(&format!("pid {pid} ")) || text.contains(&format!("PID {pid} ")),
            "{arguments:?}: {text}"
        );
        assert!(fs::read(&store).unwrap() == before, "{arguments:?}");
    }

    fs::remove_file(gateway.home().join("state.db-wal")).unwrap();
    let (code, text) = run(&gateway, &["doctor"]).await;
    assert_eq!(code, Some(1), "{text}");
    let note = format!("(the host gateway (PID {pid}) serving profiles default)");
    assert!(text.contains(&note), "{text}");

    gateway.send_signal(rustix::process::Signal::TERM);
    gateway.wait().await;
    let (code, text) = run(&gateway, &["sessions", "optimize"]).await;
    assert_eq!(code, Some(0), "{text}");
}
