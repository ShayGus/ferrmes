//! Runs the program as the `hermes` command runs it, with an agent that follows a script.

mod kit;

use std::{os::unix::fs::PermissionsExt, process::Stdio, time::Duration};

use kit::{A_MOMENT, Client, Gateway, command, soon};
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite;

#[test]
fn home_permissions_preserve_read_and_search_but_refuse_world_write() {
    for mode in [0o700, 0o755, 0o701, 0o750] {
        check_home_permissions(mode, "", "", "", true);
    }
    for mode in [0o702, 0o777] {
        check_home_permissions(mode, "", "", "", false);
    }
}

#[test]
fn home_permissions_allow_group_write_only_for_the_owners_private_group() {
    let root = tempfile::tempdir().unwrap();
    let metadata = std::fs::metadata(root.path()).unwrap();
    let uid = std::os::unix::fs::MetadataExt::uid(&metadata);
    let gid = std::os::unix::fs::MetadataExt::gid(&metadata);
    let owner = format!("operator:x:{uid}:{gid}::/unused:/bin/sh");
    let private = format!("operator:x:{gid}:");
    let other_uid = uid.checked_add(1).unwrap();
    let unrelated_group = gid.checked_add(1).unwrap();
    let other_primary = format!("{owner}\nother:x:{other_uid}:{gid}::/unused:/bin/sh");
    let unrelated = format!("{owner}\nother:x:{other_uid}:{unrelated_group}::/unused:/bin/sh");

    check_home_permissions(0o770, &owner, &private, &owner, true);
    check_home_permissions(
        0o770,
        &owner,
        &format!("{private}operator"),
        &unrelated,
        true,
    );
    check_home_permissions(0o770, &owner, &format!("{private}other"), &owner, false);
    check_home_permissions(0o770, &owner, &private, &other_primary, false);
    check_home_permissions(0o770, &owner, &format!("shared:x:{gid}:"), &owner, false);
    check_home_permissions(
        0o770,
        &format!("operator:x:{uid}:{unrelated_group}::/unused:/bin/sh"),
        &private,
        &owner,
        false,
    );
    check_home_permissions(0o770, &owner, &private, "", false);
    check_home_permissions(0o770, &owner, &private, "invalid account record", false);
    check_home_permissions(0o770, &owner, "invalid group record", &owner, false);
    check_home_permissions(0o770, "", "", "", false);
    check_home_permissions(0o772, &owner, &private, &owner, false);
}

fn check_home_permissions(mode: u32, owner: &str, group: &str, accounts: &str, allowed: bool) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = root.path().join("bin");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&bin).unwrap();
    if !owner.is_empty() {
        let metadata = std::fs::metadata(&home).unwrap();
        let uid = std::os::unix::fs::MetadataExt::uid(&metadata);
        let gid = std::os::unix::fs::MetadataExt::gid(&metadata);
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in\n'passwd {uid}') printf '%s\\n' '{owner}';;\n'group {gid}') printf '%s\\n' '{group}';;\npasswd) printf '%s\\n' '{accounts}';;\n*) exit 1;;\nesac\n"
        );
        let executable = bin.join("getent");
        std::fs::write(&executable, script).unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::fs::write(
        home.join("config.yaml"),
        "gateway: {unmanaged_idle_exit_seconds: 0.01}\n",
    )
    .unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(mode)).unwrap();
    let output = command(&home)
        .arg("--idle-exit")
        .env("PATH", &bin)
        // As in a container. Without it, the gateway closes the home to others.
        .env("HERMES_SKIP_CHMOD", "1")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(i32::from(!allowed)),
        "mode {mode:o}, group {group:?}, accounts {accounts:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    if allowed {
        let state: Value =
            serde_json::from_slice(&std::fs::read(home.join("gateway_state.json")).unwrap())
                .unwrap();
        assert_eq!(state["gateway_state"], "stopped");
        assert_eq!(
            std::fs::metadata(&home).unwrap().permissions().mode() & 0o777,
            mode
        );
    } else {
        assert!(String::from_utf8_lossy(&output.stderr).contains("other users cannot change"));
        for file in ["gateway.lock", "gateway.sock", "gateway_state.json"] {
            assert!(!home.join(file).exists(), "{file}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn home_permissions_refuse_a_group_write_mask_with_an_access_acl() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("config.yaml"),
        "gateway: {unmanaged_idle_exit_seconds: 0.01}\n",
    )
    .unwrap();
    let uid = rustix::process::getuid().as_raw();
    let mut acl = 2_u32.to_le_bytes().to_vec();
    for (tag, permissions, id) in [
        (0x01_u16, 0o7_u16, u32::MAX),
        (0x02, 0o7, uid.checked_add(1).unwrap()),
        (0x04, 0o0, u32::MAX),
        (0x10, 0o7, u32::MAX),
        (0x20, 0o0, u32::MAX),
    ] {
        acl.extend(tag.to_le_bytes());
        acl.extend(permissions.to_le_bytes());
        acl.extend(id.to_le_bytes());
    }
    rustix::fs::setxattr(
        root.path(),
        "system.posix_acl_access",
        &acl,
        rustix::fs::XattrFlags::empty(),
    )
    .unwrap();
    let output = command(root.path())
        .arg("--idle-exit")
        .env("HERMES_SKIP_CHMOD", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("other users cannot change"));
    assert!(!root.path().join("gateway.lock").exists());
}

#[tokio::test]
async fn all_clients_of_a_chat_get_the_same_events_with_their_numbers() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let mut viewer = gateway.connect().await;
    viewer.resume(&chat).await;

    let message = json!({"session_id": chat, "input_id": "a", "text": "say Green| is a color."});
    let accepted = client.call("prompt.submit", message).await;
    assert_eq!(accepted["result"]["status"], "queued");
    let mut events = Vec::new();
    for number in 1..=7 {
        let event = client.event().await;
        assert_eq!(event["session_id"], chat);
        assert_eq!(event["seq"], number);
        assert_eq!(viewer.event().await, event);
        events.push(event);
    }
    let kinds: Vec<_> = events.iter().map(|event| event["type"].clone()).collect();
    assert_eq!(
        kinds,
        [
            "session.info",
            "message.start",
            "session.info",
            "message.delta",
            "message.delta",
            "message.complete",
            "session.info",
        ]
    );
    let waiting = |event: usize| events[event]["payload"]["pending"].clone();
    assert_eq!(waiting(0)[0]["status"], "queued");
    assert_eq!(waiting(2)[0]["status"], "started");
    assert_eq!(waiting(6), json!([]));
    assert_eq!(events[5]["payload"]["text"], "Green is a color.");

    let receipt = client
        .receipt(&chat, &accepted["result"]["admission_id"])
        .await;
    assert_eq!(receipt["outcome"], "completed");
    assert_eq!(receipt["result"]["final_response"], "Green is a color.");
}

#[tokio::test]
async fn a_client_can_end_only_its_own_subscription() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let mut other = gateway.connect().await;
    let chat = client.new_chat().await;
    client.send(&chat, "a", "wait").await;
    client.event_of_type("message.delta").await;

    let token = |shown: &Value| shown["subscription_id"].as_str().unwrap().to_owned();
    let detach = |token: &str| json!({"session_id": chat, "subscription_id": token});
    let own = token(&client.resume(&chat).await);
    let of_other = token(&other.resume(&chat).await);
    for (token, is_its_own) in [(&of_other, false), (&own, true), (&own, false)] {
        let answer = client.call("session.detach", detach(token)).await;
        assert_eq!(
            answer["result"],
            json!({"session_id": chat, "subscription_id": token, "detached": is_its_own})
        );
    }
    let refused = client.send(&chat, "b", "wait").await;
    assert_eq!(refused["error"]["message"], "permission_denied");
    assert_eq!(refused["error"]["data"]["field"], "subscription");

    let shown = client.resume(&chat).await;
    assert_eq!(shown["running"], true, "the turn goes on without a client");
    assert_ne!(token(&shown), own);
    client
        .call("session.interrupt", json!({"session_id": chat}))
        .await;
    for watcher in [&mut client, &mut other] {
        let end = watcher.event_of_type("message.complete").await;
        assert_eq!(end["status"], "interrupted");
    }
}

#[tokio::test]
async fn a_message_waits_for_the_turn_before_it() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.send(&chat, "a", "wait").await;
    client.send(&chat, "b", "say Done.").await;
    client.event_of_type("message.delta").await;
    client
        .call("session.interrupt", json!({"session_id": chat}))
        .await;
    for (status, text) in [("interrupted", "Wait"), ("complete", "Done.")] {
        let end = client.event_of_type("message.complete").await;
        assert_eq!(
            (&end["status"], &end["text"]),
            (&status.into(), &text.into())
        );
    }
}

#[tokio::test]
async fn a_message_that_is_sent_two_times_runs_one_time() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let message = |text: &str| json!({"session_id": chat, "submission_id": "a", "text": text});
    let first = client.call("prompt.submit", message("say Yes.")).await;
    client.event_of_type("message.complete").await;
    let second = client.call("prompt.submit", message("say Yes.")).await;
    assert_eq!(
        second["result"]["admission_id"],
        first["result"]["admission_id"]
    );
    assert_eq!(second["result"]["status"], "terminal");
    // The same text can be written in another way.
    let escaped = format!(
        r#"{{"method":"prompt.submit","params":{{"session_id":"{chat}","input_id":"a","text":"\u0073ay Yes."}}}}"#
    );
    let third = client.call_raw(&escaped).await;
    assert_eq!(third["result"], second["result"]);

    let mut for_model = message("say Yes.");
    for_model["api_text"] = "[voice] say Yes.".into();
    let mut finite = message("say Yes.");
    finite["finite"] = true.into();
    for changed in [message("say No."), for_model, finite] {
        let refused = client.call("prompt.submit", changed).await;
        assert_eq!(refused["error"]["data"]["reason"], "admission_conflict");
    }
}

/// The cases of `test_local_create_alias_retry.py` in Hermes. The gateway saves the chat, so it compares the
/// requests.
#[tokio::test]
async fn a_request_for_a_chat_that_is_sent_again_must_be_the_same() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let request = |model: &str| json!({"request_id": "a", "source": "cli", "model": model});
    let first = client.call("session.create", request("large")).await;
    let again = client.call("session.create", request("large")).await;
    assert_eq!(again["result"]["session_id"], first["result"]["session_id"]);
    let changed = client.call("session.create", request("small")).await;
    assert_eq!(changed["error"]["message"], "invalid_params");
}

#[tokio::test]
async fn a_client_that_does_not_read_is_dropped_and_the_others_go_on() {
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.3}\n";
    let mut gateway = Gateway::start_with("home", config, &["--idle-exit"]).await;
    let mut slow = gateway.connect().await;
    let chat = slow.new_chat().await;
    let mut fast = gateway.connect().await;
    fast.resume(&chat).await;
    slow.send(&chat, "a", "flood").await;
    let done = fast.event_of_type("message.complete").await;
    assert_eq!(done["text"].as_str().unwrap().len(), 8_000 * 4096);
    drop(fast);
    // The slow client still has its connection, but the gateway does not wait for it.
    assert!(gateway.wait().await.success());
    drop(slow);
}

#[tokio::test]
async fn a_new_agent_starts_after_the_first_one_broke() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let accepted = client.send(&chat, "a", "break").await;
    client.read_to_the_end().await;

    // The client connects again, and then the person decides about the lost turn.
    let mut client = gateway.connect().await;
    let shown = client.resume(&chat).await;
    assert_eq!(shown["pending"][0]["status"], "unknown");
    let lost = json!({
        "session_id": chat,
        "admission_id": accepted["result"]["admission_id"],
        "execution_generation": 1,
    });
    client.call("prompt.resolve_unknown", lost).await;
    let receipt = client.ask(&chat, "say Yes.").await;
    assert_eq!(receipt["result"]["final_response"], "Yes.");
}

#[tokio::test]
async fn the_agent_answers_the_requests_that_the_gateway_does_not_know() {
    let gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let answer = client.call("commands.catalog", json!({})).await;
    assert_eq!(
        answer["error"],
        json!({"code": -32601, "message": "unknown", "data": {"reason": "unknown_method"}})
    );
}

#[tokio::test]
async fn only_a_client_with_a_new_ticket_can_connect() {
    let gateway = Gateway::start().await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let request = gateway.ticket_request().await;
    let ticket = async || {
        let reply = gateway.control(&request).await;
        reply["result"]["ticket"].as_str().unwrap().to_owned()
    };
    let is_refused = async |ticket: Option<&str>, headers: &[(&'static str, &str)]| {
        let refusal = Client::open(origin, ticket, headers).await.err();
        matches!(refusal, Some(tungstenite::Error::Http(answer)) if answer.status() == 403)
    };

    assert!(is_refused(None, &[]).await);
    assert!(is_refused(Some("0123456789abcdef"), &[]).await);
    assert!(is_refused(Some(&ticket().await), &[("origin", origin)]).await);
    assert!(is_refused(Some(&ticket().await), &[("host", "example.com")]).await);
    let good = ticket().await;
    assert!(!is_refused(Some(&good), &[]).await);
    assert!(
        is_refused(Some(&good), &[]).await,
        "a ticket works one time"
    );

    for (field, value, reason) in [
        ("instance_id", "another", "stale runtime instance"),
        ("purpose", "worker", "bootstrap binding rejected"),
        // A gateway that restarts cannot give a ticket later.
        ("restart_wait", "wait", "invalid bootstrap parameters"),
        ("more", "x", "invalid bootstrap parameters"),
    ] {
        let mut changed = request.clone();
        changed["params"][field] = value.into();
        let refused = gateway.control(&changed).await;
        assert_eq!(refused["error"], format!("PermissionError: {reason}"));
    }
    for (field, value) in [("protocol", 2.into()), ("more", Value::Null)] {
        let mut changed = request.clone();
        changed[field] = value;
        let refused = gateway.control(&changed).await;
        assert_eq!(
            refused["error"],
            "PermissionError: invalid bootstrap envelope"
        );
    }
    let mut with_defaults = request.clone();
    with_defaults["params"]["scope"] = "profile".into();
    with_defaults["params"]["restart_wait"] = "refuse".into();
    assert_eq!(gateway.control(&with_defaults).await["ok"], true);
}

#[tokio::test]
async fn the_control_socket_answers_and_is_private() {
    let gateway = Gateway::start().await;
    let identity = gateway.identity().await;
    assert_eq!(identity["state"], "ready");
    assert_eq!(identity["capabilities"], json!(["session-authority-v1"]));
    assert_eq!(identity["pid"], gateway.process.id());
    let status = gateway
        .control(&json!({"protocol": 1, "id": "x", "verb": "status"}))
        .await;
    assert_eq!((&status["ok"], &status["id"]), (&true.into(), &"x".into()));
    assert_eq!(status["result"]["gateway_state"], "running");
    let unknown = gateway
        .control(&json!({"protocol": 1, "verb": "rescan"}))
        .await;
    assert_eq!(unknown["ok"], false);
    let verbs = unknown["supported_verbs"].as_array().unwrap();
    assert!(verbs.contains(&"identify".into()) && verbs.contains(&"status".into()));

    for file in ["gateway.sock", "gateway.lock"] {
        let path = if file == "gateway.sock" {
            gateway.socket_path()
        } else {
            gateway.home().join(file)
        };
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
}

#[tokio::test]
async fn a_home_with_a_long_path_has_its_socket_in_another_folder() {
    let mut gateway = Gateway::start_with(&"long".repeat(30), "", &[]).await;
    let socket = gateway.socket_path();
    assert!(!socket.starts_with(gateway.home()));
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    assert_eq!(client.ask(&chat, "say Yes.").await["outcome"], "completed");
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());
    assert!(!socket.exists());
    assert!(!gateway.home().join("gateway.sock.path").exists());
}

#[tokio::test]
async fn a_second_gateway_does_not_start() {
    let mut gateway = Gateway::start().await;
    let mut start = command(gateway.home());
    let second = start.stderr(Stdio::piped()).output().unwrap();
    assert!(second.status.success());
    let reason = String::from_utf8(second.stderr).unwrap();
    assert!(
        reason.starts_with("ferrmes: a gateway already runs for this home"),
        "{reason}"
    );
    assert_eq!(gateway.identity().await["pid"], gateway.process.id());

    // After a kill, the files of the first gateway do not stop a new one.
    gateway.send_signal(Signal::KILL);
    assert!(!gateway.wait().await.success());
    let old = gateway.state();
    gateway.process = command(gateway.home()).spawn().unwrap();
    soon(async {
        while gateway.state() == old {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

#[tokio::test]
async fn a_signal_ends_the_turn_and_removes_the_files() {
    let mut gateway = Gateway::start().await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.send(&chat, "a", "wait").await;
    client.event_of_type("message.delta").await;
    gateway.send_signal(Signal::TERM);
    let end = client.event_of_type("message.complete").await;
    assert_eq!(end["status"], "interrupted");
    assert_eq!(client.event().await["type"], "session.info");
    assert!(
        client.event().await.is_null(),
        "the gateway closes the connection"
    );
    // Nobody announced the signal, so the service manager must start the gateway again.
    assert_eq!(gateway.wait().await.code(), Some(1));
    assert!(!gateway.home().join("gateway.sock").exists());
    assert!(!gateway.home().join("gateway.pid").exists());
    assert_eq!(gateway.state()["gateway_state"], "running");
}

#[tokio::test]
async fn a_gateway_that_a_client_started_ends_when_nobody_uses_it() {
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.3}\n";
    let mut gateway = Gateway::start_with("home", config, &["--idle-exit"]).await;
    let mut client = gateway.connect().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let chat = client.new_chat().await;
    assert_eq!(client.ask(&chat, "say Yes.").await["outcome"], "completed");
    drop(client);
    assert!(gateway.wait().await.success());
    let reason = "auto-started gateway idle for 0s (gateway.unmanaged_idle_exit_seconds)";
    assert_eq!(gateway.state()["exit_reason"], reason);
}

#[tokio::test]
async fn a_gateway_of_a_supervisor_does_not_end_when_nobody_uses_it() {
    let mut gateway = Gateway::start().await;
    let mut start = command(gateway.home());
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.01}\n";
    std::fs::write(gateway.home().join("config.yaml"), config).unwrap();
    gateway.process = start
        .arg("--idle-exit")
        .env("INVOCATION_ID", "0")
        .spawn()
        .unwrap();
    gateway.wait_for_the_socket().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let identity = gateway.identity().await;
    assert_eq!(identity["state"], "ready");
    assert_eq!(identity["supervisor"], "systemd");
}

/// The case of `test_process_hermes_home_expansion.py` in Hermes.
#[test]
fn the_path_of_the_home_can_have_a_tilde_and_a_variable() {
    let user = tempfile::tempdir().unwrap();
    let home = user.path().join("a/b");
    std::fs::create_dir_all(&home).unwrap();
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.01}\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    let status = command(&home)
        .arg("--idle-exit")
        .env("HOME", user.path())
        .env("NAME", "b")
        .env("HERMES_HOME", "~/a/$NAME")
        .status()
        .unwrap();
    assert!(status.success());
    assert!(home.join("gateway_state.json").exists());
}
