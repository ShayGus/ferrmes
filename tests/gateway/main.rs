//! Runs the program as the `hermes` command runs it, with a model server that follows a script.

mod kit;

use std::{os::unix::fs::PermissionsExt, process::Stdio, time::Duration};

use axum::http::StatusCode;
use kit::{
    A_MOMENT, Client, Gateway, HALF_A_PAIR, INSTEAD_OF_HALF_A_PAIR, Model, Reply, command, soon,
};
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
    let other_gid = gid.checked_add(1).unwrap();
    let other_primary = format!("{owner}\nother:x:{other_uid}:{gid}::/unused:/bin/sh");
    let unrelated = format!("{owner}\nother:x:{other_uid}:{other_gid}::/unused:/bin/sh");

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
        &format!("operator:x:{uid}:{other_gid}::/unused:/bin/sh"),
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
    let output = command(root.path()).arg("--idle-exit").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("other users cannot change"));
    assert!(!root.path().join("gateway.lock").exists());
}

#[tokio::test]
async fn a_question_goes_to_the_model_and_the_answer_comes_back_in_parts() {
    let model = Model::start([Reply::Text(&["Grün 😀", " is", " a color."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;

    let params =
        json!({"session_id": chat, "input_id": "a", "text": "What is green?", "finite": true});
    let accepted = client.call("prompt.submit", params).await;
    assert_eq!(accepted["result"]["status"], "queued");
    let mut events = Vec::new();
    while events
        .last()
        .is_none_or(|(kind, _)| kind != "message.complete")
    {
        let event = client.event().await;
        assert_eq!(event["session_id"], chat);
        assert_eq!(event["seq"], events.len() + 1);
        events.push((
            event["type"].as_str().unwrap().to_owned(),
            event["payload"].clone(),
        ));
    }
    let kinds: Vec<_> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "session.info",
            "message.start",
            "session.info",
            "message.delta",
            "message.delta",
            "message.delta",
            "session.usage",
            "message.complete",
        ]
    );
    assert_eq!(events[0].1["pending"][0]["status"], "queued");
    assert_eq!(events[2].1["pending"][0]["status"], "started");
    // The offsets count UTF-16 units, and the smiley has two.
    let offsets: Vec<_> = events[3..6]
        .iter()
        .map(|(_, part)| part["offset"].clone())
        .collect();
    assert_eq!(offsets, [0, 7, 10]);
    assert_eq!(events[7].1["text"], "Grün 😀 is a color.");
    let done = client.event().await;
    assert_eq!(done["type"], "session.info");
    assert_eq!(done["payload"]["pending"], json!([]));

    let receipt = client
        .receipt(&chat, &accepted["result"]["admission_id"])
        .await;
    assert_eq!(receipt["outcome"], "completed");
    assert_eq!(receipt["usage"]["input_tokens"], 60);
    assert_eq!(receipt["usage"]["cache_read_tokens"], 40);
    let result = &receipt["result"];
    assert_eq!(result["final_response"], "Grün 😀 is a color.");
    assert_eq!(
        (&result["completed"], &result["failed"]),
        (&true.into(), &false.into())
    );
    assert_eq!(
        result["messages"],
        json!([{"role": "assistant", "content": "Grün 😀 is a color."}])
    );

    let request = &model.requests()[0];
    assert_eq!(
        (&request["model"], &request["stream"]),
        (&"small".into(), &true.into())
    );
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "What is green?".to_owned())]
    );
}

#[tokio::test]
async fn the_model_gets_the_whole_chat_with_each_question() {
    let model = Model::start([Reply::Text(&["One."]), Reply::Text(&["Two."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let first = json!({"session_id": chat, "input_id": "a", "text": "First?", "api_text": "[voice] First?"});
    client.call("prompt.submit", first).await;
    client.event_of_type("message.complete").await;
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "[voice] First?".to_owned())]
    );
    // The longer text was only for the turn of the message.
    let receipt = client.ask(&chat, "Second?").await;
    let chat_so_far = [
        ("user", "First?"),
        ("assistant", "One."),
        ("user", "Second?"),
    ];
    assert_eq!(
        model.last_chat(),
        chat_so_far.map(|(role, text)| (role.to_owned(), text.to_owned()))
    );
    // The result counts the tokens of the whole chat, and the receipt those of the last turn.
    assert_eq!(receipt["result"]["total_tokens"], 220);
    assert_eq!(receipt["usage"]["total_tokens"], 110);

    let mut other = gateway.connect().await;
    let resumed = other
        .call("session.resume", json!({"session_id": chat}))
        .await;
    assert_eq!(resumed["result"]["message_count"], 4);
    assert_eq!(
        resumed["result"]["messages"][3],
        json!({"role": "assistant", "content": "Two."})
    );
}

#[tokio::test]
async fn half_a_surrogate_pair_comes_back_as_it_was_and_the_model_gets_a_replacement() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let submit = format!(
        r#"{{"method":"prompt.submit","params":{{"session_id":"{chat}","input_id":"a","text":"b{HALF_A_PAIR}c"}}}}"#
    );
    client.call_raw(&submit).await;
    let queue = client.event_of_type("session.info").await;
    assert_eq!(
        queue["pending"][0]["text"],
        format!("b{INSTEAD_OF_HALF_A_PAIR}c")
    );
    client.event_of_type("message.complete").await;
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "b\u{fffd}c".to_owned())]
    );
}

#[tokio::test]
async fn a_refused_key_ends_the_turn_and_the_key_is_not_shown() {
    let model = Model::start([Reply::Refused(StatusCode::UNAUTHORIZED, "bad key secret-1")]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "Hello?").await;
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["result"]["failure_reason"], "auth");
    assert_eq!(receipt["result"]["error"], "HTTP 401: bad key [key]");
    assert!(!receipt.to_string().contains("secret-1"));
    assert_eq!(model.requests().len(), 1);
}

#[tokio::test]
async fn a_problem_that_can_pass_is_tried_again() {
    let busy = || Reply::Refused(StatusCode::TOO_MANY_REQUESTS, "slow down");
    let model = Model::start([busy(), Reply::Text(&["Now."]), busy(), busy(), busy()]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "Hello?").await;
    assert_eq!(receipt["result"]["final_response"], "Now.");
    assert_eq!(receipt["result"]["api_calls"], 2);

    let receipt = client.ask(&chat, "Again?").await;
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["result"]["failure_reason"], "rate_limit");
    assert_eq!(model.requests().len(), 5);
}

#[tokio::test]
async fn an_answer_that_breaks_off_is_not_a_complete_answer() {
    let model = Model::start([Reply::CutOff("Half of")]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "Hello?").await;
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["result"]["partial"], true);
    assert_eq!(receipt["result"]["completed"], false);
    assert!(
        receipt["result"]["final_response"]
            .as_str()
            .unwrap()
            .starts_with("Half of\n\n")
    );
    // The person saw a part, so the same question is not sent again.
    assert_eq!(model.requests().len(), 1);
}

#[tokio::test]
async fn a_client_can_stop_a_turn_and_the_next_message_then_runs() {
    let model = Model::start([Reply::Stuck("Wait"), Reply::Text(&["Done."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let send = |id: &str| json!({"session_id": chat, "input_id": id, "text": id});
    client.call("prompt.submit", send("first")).await;
    client.call("prompt.submit", send("second")).await;
    client.event_of_type("message.delta").await;

    let stop = |generation: u32| json!({"session_id": chat, "execution_generation": generation});
    let refused = client.call("session.interrupt", stop(7)).await;
    assert_eq!(refused["error"]["data"]["reason"], "stale_generation");
    let stopped = client.call("session.interrupt", stop(1)).await;
    assert_eq!(stopped["result"]["execution_state"], "running");
    assert_eq!(
        client.event_of_type("message.complete").await["status"],
        "interrupted"
    );
    assert_eq!(
        client.event_of_type("message.complete").await["text"],
        "Done."
    );
}

#[tokio::test]
async fn a_message_that_is_sent_two_times_runs_one_time() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    assert_eq!(
        client.new_chat().await,
        chat,
        "the same request gives the same chat"
    );

    let message = |text: &str| json!({"session_id": chat, "submission_id": "a", "text": text});
    let first = client.call("prompt.submit", message("Hello?")).await;
    client.event_of_type("message.complete").await;
    let second = client.call("prompt.submit", message("Hello?")).await;
    assert_eq!(
        second["result"]["admission_id"],
        first["result"]["admission_id"]
    );
    assert_eq!(second["result"]["status"], "terminal");
    let other = client
        .call("prompt.submit", message("Something else"))
        .await;
    assert_eq!(other["error"]["data"]["reason"], "admission_conflict");
    assert_eq!(model.requests().len(), 1);
}

#[tokio::test]
async fn a_client_that_does_not_read_is_dropped_and_the_others_go_on() {
    let model = Model::start([Reply::Long(8_000)]).await;
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.3}\n";
    let mut gateway = Gateway::start_with(&model, "home", config, &["--idle-exit"]).await;
    let mut slow = gateway.connect().await;
    let chat = slow.new_chat().await;
    let mut fast = gateway.connect().await;
    fast.call("session.resume", json!({"session_id": chat}))
        .await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    slow.call("prompt.submit", message).await;
    let done = fast.event_of_type("message.complete").await;
    assert_eq!(done["text"].as_str().unwrap().len(), 8_000 * 4096);
    drop(fast);
    // The slow client still has its connection, but the gateway does not wait for it.
    assert!(gateway.wait().await.success());
    drop(slow);
}

#[tokio::test]
async fn a_request_that_is_not_ported_gets_a_clear_answer() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;

    let unknown = client
        .call("session.export", json!({"session_id": chat}))
        .await;
    assert_eq!(unknown["error"]["code"], -32601);
    assert_eq!(unknown["error"]["data"]["reason"], "unknown_method");
    let tools = json!({"request_id": "b", "source": "cli", "toolsets": "web"});
    let refused = client.call("session.create", tools).await;
    assert_eq!(refused["error"]["code"], 4001);
    assert_eq!(refused["error"]["message"], "invalid_params");
    assert!(
        refused["error"]["data"]["detail"]
            .as_str()
            .unwrap()
            .contains("`toolsets`")
    );
    let missing = client
        .call("session.resume", json!({"session_id": "local-0"}))
        .await;
    assert_eq!(missing["error"]["message"], "not_found");

    let mut other = gateway.connect().await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    let refused = other.call("prompt.submit", message).await;
    assert_eq!(refused["error"]["data"]["field"], "subscription");
}

#[tokio::test]
async fn a_chat_without_a_usable_model_says_what_is_missing() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    std::fs::write(
        gateway.home().join("config.yaml"),
        "model: {provider: anthropic, default: m}",
    )
    .unwrap();
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "Hello?").await;
    assert_eq!(receipt["outcome"], "failed");
    assert!(
        receipt["result"]["error"]
            .as_str()
            .unwrap()
            .contains("`anthropic`")
    );
}

#[tokio::test]
async fn only_a_client_with_a_new_ticket_can_connect() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let ask = |instance_id: &Value, purpose: &str| {
        json!({"protocol": 1, "verb": "session-ticket", "params": {
            "profile_id": identity["hermes_home"], "instance_id": instance_id, "purpose": purpose,
        }})
    };
    let ticket = async || {
        let request = ask(&identity["instance_id"], "interactive");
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

    let old = gateway
        .control(&ask(&"another".into(), "interactive"))
        .await;
    assert_eq!(old["error"], "PermissionError: stale runtime instance");
    let worker = gateway
        .control(&ask(&identity["instance_id"], "worker"))
        .await;
    assert_eq!(
        worker["error"],
        "PermissionError: bootstrap binding rejected"
    );
}

#[tokio::test]
async fn the_control_socket_answers_and_is_private() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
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
    assert_eq!(unknown["supported_verbs"], json!(["identify", "status"]));

    for file in [
        "gateway.sock",
        "gateway.lock",
        "gateway.pid",
        "gateway_state.json",
    ] {
        let path = if file == "gateway.sock" {
            gateway.socket_path()
        } else {
            gateway.home().join(file)
        };
        let mode = std::fs::metadata(path)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
}

#[tokio::test]
async fn a_home_with_a_long_path_has_its_socket_in_another_folder() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let mut gateway = Gateway::start_with(&model, &"long".repeat(30), "", &[]).await;
    let socket = gateway.socket_path();
    assert!(!socket.starts_with(gateway.home()));
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    assert_eq!(client.ask(&chat, "Hello?").await["outcome"], "completed");
    gateway.send_signal(Signal::TERM);
    assert!(gateway.wait().await.success());
    assert!(!socket.parent().unwrap().exists());
    assert!(!gateway.home().join("gateway.sock.path").exists());
}

#[tokio::test]
async fn a_second_gateway_does_not_start() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut start = command(gateway.home());
    let second = start.stderr(Stdio::piped()).output().unwrap();
    assert_eq!(second.status.code(), Some(1));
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
    let model = Model::start([Reply::Stuck("Wait")]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    client.call("prompt.submit", message).await;
    client.event_of_type("message.delta").await;
    gateway.send_signal(Signal::TERM);
    let end = client.event_of_type("message.complete").await;
    assert_eq!(end["status"], "interrupted");
    assert_eq!(client.event().await["type"], "session.info");
    assert!(
        client.event().await.is_null(),
        "the gateway closes the connection"
    );
    assert!(gateway.wait().await.success());
    assert!(!gateway.home().join("gateway.sock").exists());
    assert!(!gateway.home().join("gateway.pid").exists());
    assert_eq!(gateway.state()["gateway_state"], "stopped");
}

#[tokio::test]
async fn a_gateway_that_a_client_started_ends_when_nobody_uses_it() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.3}\n";
    let mut gateway = Gateway::start_with(&model, "home", config, &["--idle-exit"]).await;
    let mut client = gateway.connect().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let chat = client.new_chat().await;
    assert_eq!(client.ask(&chat, "Hello?").await["outcome"], "completed");
    drop(client);
    assert!(gateway.wait().await.success());
    let reason = "auto-started gateway idle for 0.3s (gateway.unmanaged_idle_exit_seconds)";
    assert_eq!(gateway.state()["exit_reason"], reason);
}
