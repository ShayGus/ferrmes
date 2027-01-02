//! Runs the program as the `hermes` command runs it, with a model server that follows a script.

mod a2a;
mod agent;
mod api;
#[path = "../common/mod.rs"]
mod brand_oracle;
mod chats;
mod disk_watchdog;
mod email;
mod hermes;
mod kit;
#[cfg(target_os = "linux")]
mod plugin_install;
mod plugins;
#[path = "../../crates/channels/src/testing/port.rs"]
mod port;
mod program_folder;
mod python_runtime;
mod relay;
mod repair;
mod saved;
mod sms;
mod talks;
mod telegram;
#[expect(dead_code, reason = "other tests use the certificate for localhost")]
#[path = "../../crates/channels/src/testing/tls.rs"]
mod tls;
mod webhooks;
mod whatsapp;
mod whatsapp_business;

use std::{os::unix::fs::PermissionsExt, time::Duration};

use axum::http::StatusCode;
use kit::{
    A_MOMENT, Client, End, Gateway, Model, Reply, chat_in, command, command_with_umask, output_of,
    soon,
};
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite;

/// The rights stay as they are here, because `HERMES_SKIP_CHMOD` is set. `hermes.rs` has the cases without it.
#[tokio::test]
async fn a_home_that_a_shared_group_can_write_to_gives_no_ticket() {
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
    let with_owner = format!("{private}operator");
    let with_other = format!("{private}other");
    let shared = format!("shared:x:{gid}:");
    let other_group = format!("operator:x:{uid}:{unrelated_group}::/unused:/bin/sh");

    for (mode, owner, group, accounts, gives) in [
        (0o750, "", "", "", true),
        (0o770, &*owner, &*private, &*owner, true),
        (0o770, &owner, &with_owner, &unrelated, true),
        (0o770, &owner, &with_other, &owner, false),
        (0o770, &owner, &private, &other_primary, false),
        (0o770, &owner, &shared, &owner, false),
        (0o770, &other_group, &private, &owner, false),
        (0o770, &owner, &private, "", false),
        (0o770, &owner, &private, "invalid account record", false),
        (0o770, &owner, "invalid group record", &owner, false),
        (0o770, "", "", "", false),
        (0o772, &owner, &private, &owner, false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (home, bin) = (root.path().join("home"), root.path().join("bin"));
        std::fs::create_dir(&home).unwrap();
        std::fs::create_dir(&bin).unwrap();
        if !owner.is_empty() {
            let script = format!(
                "#!/bin/sh\ncase \"$*\" in\n'passwd {uid}') printf '%s\\n' '{owner}';;\n'group {gid}') printf '%s\\n' '{group}';;\npasswd) printf '%s\\n' '{accounts}';;\n*) exit 1;;\nesac\n"
            );
            let executable = bin.join("getent");
            std::fs::write(&executable, script).unwrap();
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(
            gives_a_ticket(root, home, &bin).await,
            gives,
            "mode {mode:o}, owner {owner:?}, group {group:?}, accounts {accounts:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_home_that_a_named_user_can_write_to_gives_no_ticket() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir(&home).unwrap();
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
        &home,
        "system.posix_acl_access",
        &acl,
        rustix::fs::XattrFlags::empty(),
    )
    .unwrap();
    assert!(!gives_a_ticket(root, home, std::path::Path::new("/usr/bin")).await);
}

/// Starts a gateway that does not change the rights of its home, and asks for a ticket.
async fn gives_a_ticket(
    root: tempfile::TempDir,
    home: std::path::PathBuf,
    path: &std::path::Path,
) -> bool {
    let process = command(&home)
        .env("HERMES_SKIP_CHMOD", "1")
        .env("PATH", path)
        .spawn()
        .unwrap();
    let gateway = Gateway::of(root, home, process);
    gateway.wait_for_the_start().await;
    let answer = gateway.control(&gateway.ticket_request().await).await;
    if answer["ok"] == false {
        let error = "PermissionError: authenticated runtime bootstrap unavailable";
        assert_eq!(answer["error"], error);
    }
    answer["ok"] == true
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
            "agent.step",
            // The line that says that the model works comes and goes.
            "thinking.delta",
            "thinking.delta",
            "message.delta",
            "message.delta",
            "message.delta",
            "thinking.delta",
            "session.usage",
            "message.complete",
        ]
    );
    assert_eq!(events[0].1["pending"][0]["status"], "queued");
    assert_eq!(events[2].1["pending"][0]["status"], "started");
    // The offsets count UTF-16 units, and the smiley has two.
    let offsets: Vec<_> = events[6..9]
        .iter()
        .map(|(_, part)| part["offset"].clone())
        .collect();
    assert_eq!(offsets, [0, 7, 10]);
    assert_eq!(events[11].1["text"], "Grün 😀 is a color.");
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
        texts(&result["messages"]),
        json!([{"role": "assistant", "content": "Grün 😀 is a color."}])
    );
    let only_the_end =
        json!({"session_id": chat, "admission_id": accepted["result"]["admission_id"]});
    let end = client.call("prompt.receipt", only_the_end).await["result"].take();
    assert_eq!(end["outcome"], "completed");
    assert_eq!((end.get("result"), end.get("usage")), (None, None));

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

/// Only who wrote each message, and the text of it. `chats.rs` compares the other fields with Hermes.
fn texts(messages: &Value) -> Value {
    let messages = messages.as_array().unwrap().iter();
    messages
        .map(|message| json!({"role": message["role"], "content": message["content"]}))
        .collect()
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
    // The model gets the longer text again, and the person never sees it.
    let receipt = client.ask(&chat, "Second?").await;
    let chat_so_far = [
        ("user", "[voice] First?"),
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
        texts(&resumed["result"]["messages"]),
        json!([
            {"role": "user", "content": "First?"},
            {"role": "assistant", "content": "One."},
            {"role": "user", "content": "Second?"},
            {"role": "assistant", "content": "Two."},
        ])
    );
}

/// Hermes replaces it for the clients too, see `_sanitize_ws_text` in `tui_gateway/ws.py`.
#[tokio::test]
async fn half_a_surrogate_pair_is_replaced_for_the_clients_and_the_model() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let submit = format!(
        r#"{{"method":"prompt.submit","params":{{"session_id":"{chat}","input_id":"a","text":"b\ud83dc"}}}}"#
    );
    client.call_raw(&submit).await;
    let queue = client.event_of_type("session.info").await;
    assert_eq!(queue["pending"][0]["text"], "b\u{fffd}c");
    client.event_of_type("message.complete").await;
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "b\u{fffd}c".to_owned())]
    );
    let shown = client.resume(&chat).await;
    assert_eq!(shown["messages"][0]["content"], "b\u{fffd}c");
}

#[tokio::test]
async fn a_refused_key_ends_the_turn_and_the_key_is_not_shown() {
    let page = "<html><head><title>bad key secret-1</title></head></html>";
    for (reply, error) in [
        (
            Reply::Refused(StatusCode::UNAUTHORIZED, "bad key secret-1"),
            "HTTP 401: bad key [key]",
        ),
        (
            Reply::Raw(StatusCode::UNAUTHORIZED, page.to_owned(), End::Closed),
            "HTTP 401 — bad key [key]",
        ),
    ] {
        let model = Model::start([reply]).await;
        let gateway = Gateway::start(&model).await;
        let mut client = gateway.connect().await;
        let chat = client.new_chat().await;
        let receipt = client.ask(&chat, "Hello?").await;
        assert_eq!(receipt["outcome"], "failed");
        assert_eq!(receipt["result"]["failure_reason"], "auth");
        assert_eq!(receipt["result"]["error"], error);
        assert!(!receipt.to_string().contains("secret-1"));
        assert_eq!(model.requests().len(), 1);
    }
}

/// The server names a key that is not the one of the gateway.
#[tokio::test]
async fn the_log_hides_each_key() {
    let key = ["sk-", "abcdefgh", "ijklmnop", "qrstuvwx"].concat();
    let body = json!({"error": {"message": format!("no access with {key}")}}).to_string();
    let model = Model::start([Reply::Raw(StatusCode::UNAUTHORIZED, body, End::Closed)]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.ask(&chat, "Hello?").await;
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    for name in ["agent.log", "errors.log"] {
        let log = std::fs::read_to_string(gateway.home().join("logs").join(name)).unwrap();
        assert!(
            log.contains("no access with sk-abc...uvwx"),
            "{name}: {log}"
        );
        assert!(!log.contains(&key), "{name}: {log}");
    }
}

/// `test_rate_limited_turn_completes_with_rate_limit_and_reset_time` in
/// `tests/gateway/test_authority_turn_error_surface.py` of Hermes.
#[tokio::test]
async fn a_rate_limited_turn_ends_with_the_time_when_the_limit_ends() {
    let error = json!({"error": {"message": "slow down", "resets_at": 1_900_000_000}});
    let reply = Reply::Raw(
        StatusCode::TOO_MANY_REQUESTS,
        error.to_string(),
        End::Closed,
    );
    let model = Model::start([reply]).await;
    let config = "agent: {api_max_retries: 1}\n";
    let gateway = Gateway::start_with(&model, "home", config, &[]).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let question = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    client.call("prompt.submit", question).await;
    let surface = client.event_of_type("message.complete").await["error_surface"].take();
    assert_eq!(surface["code"], "rate_limit");
    assert_eq!(surface["retryable"], true);
    assert_eq!(surface["resets_at"], 1_900_000_000.0);
}

/// Hermes `test_streaming_capture_folds_uppercase_finish_reason` and
/// `test_normalize_finish_reason_folds_to_contract` in `test_finish_reason_normalization.py`.
#[tokio::test]
async fn an_answer_that_is_cut_goes_on_with_the_next_request() {
    const AT_THE_LIMIT: Reply = Reply::Chunks(&[
        r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": "length"}]}"#,
        r#"{"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 10}}"#,
        "[DONE]",
    ]);
    // The end of the stream without a reason is not the end of the answer.
    const WITHOUT_A_REASON: Reply = Reply::Chunks(&[
        r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": null}]}"#,
        "[DONE]",
    ]);
    for (first, what_happened) in [
        (AT_THE_LIMIT, "truncated by the output length limit"),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": "MAX_TOKENS"}]}"#,
                "[DONE]",
            ]),
            "truncated by the output length limit",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": "max_tokens"}]}"#,
                "[DONE]",
            ]),
            "truncated by the output length limit",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": "LeNgTh"}]}"#,
                "[DONE]",
            ]),
            "truncated by the output length limit",
        ),
        (WITHOUT_A_REASON, "cut off by a network error"),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Half of"}, "finish_reason": ""}]}"#,
                "[DONE]",
            ]),
            "cut off by a network error",
        ),
        (Reply::CutOff("Half of"), "cut off by a network error"),
    ] {
        let model = Model::start([first, Reply::Text(&[" it."])]).await;
        let gateway = Gateway::start(&model).await;
        let mut client = gateway.connect().await;
        let chat = client.new_chat().await;
        let receipt = client.ask(&chat, "Hello?").await;
        assert_eq!(receipt["outcome"], "completed");
        assert_eq!(receipt["result"]["final_response"], "Half of it.");
        assert_eq!(receipt["result"]["api_calls"], 2);

        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["max_tokens"], Value::Null);
        assert_eq!(requests[1]["max_tokens"], 8192);
        let messages = chat_in(&requests[1]);
        assert_eq!(
            messages[1],
            json!({"role": "assistant", "content": "Half of"})
        );
        assert_eq!(messages[2]["role"], "user");
        assert!(
            messages[2]["content"]
                .as_str()
                .unwrap()
                .contains(what_happened)
        );
    }
}

/// Hermes `test_prompt_filling_the_window_ends_the_turn_on_first_truncation` in
/// `test_length_continuation_window_headroom.py` and `collapse_continuation_trail` in `agent/turn_truncation.py`.
#[tokio::test]
async fn a_turn_after_a_full_context_has_the_partial_answer() {
    let model = Model::start([
        Reply::Truncated(""),
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {"content": "Partial report."}, "finish_reason": "length"}]}"#,
            r#"{"choices": [], "usage": {"prompt_tokens": 32638, "completion_tokens": 10}}"#,
            "[DONE]",
        ]),
        Reply::Text(&["Hello!"]),
    ]).await;
    let gateway = Gateway::start_with(&model, "home", "context_length: 32768\n", &[]).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "write me a long report").await;
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["result"]["failure_reason"], "truncated");
    assert!(
        receipt["result"]["final_response"]
            .as_str()
            .unwrap()
            .contains("Context window full")
    );
    assert_eq!(model.requests().len(), 2);
    // The text that asks to go on stays in the question, because no text came before it.
    let asked = "write me a long report\n\n[System: Your previous response was truncated by the output length limit. \
         Continue exactly where you left off. Do not restart or repeat prior text. Finish the answer directly.]";
    let shown = client.resume(&chat).await;
    assert_eq!(
        texts(&shown["messages"]),
        json!([
            {"role": "user", "content": asked},
            {"role": "assistant", "content": "Partial report."},
        ])
    );
    let receipt = client.ask(&chat, "hi").await;
    assert_eq!(receipt["outcome"], "completed");
    assert_eq!(receipt["result"]["api_calls"], 1);
    let requests = model.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2]["max_tokens"], Value::Null);
    assert_eq!(
        Value::from(chat_in(&requests[2])),
        json!([
            {"role": "user", "content": asked},
            {"role": "assistant", "content": "Partial report."},
            {"role": "user", "content": "hi"},
        ])
    );
}

/// The cases of `test_text_stream_with_final_usage_chunk_completes_as_stop` and
/// `test_last_one_usage_frame_is_a_clean_stop` in Hermes.
/// Also covers `test_streaming_capture_folds_uppercase_finish_reason`,
/// `test_normalize_finish_reason_folds_to_contract`, and `test_sparse_delta_allows_missing_optional_fields`.
#[tokio::test]
async fn some_servers_end_an_answer_without_a_reason() {
    let (replies, answers): (Vec<_>, Vec<_>) = [
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "One."}}]}"#,
                r#"{"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 10}}"#,
            ]),
            "One.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Two."}}]}"#,
                r#"{"choices": [], "lastOne": true}"#,
            ]),
            "Two.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Three."}}]}"#,
                r#"{"choices": [], "lastOne": 1}"#,
            ]),
            "Three.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Four."}}]}"#,
                r#"{"choices": [], "lastOne": "true"}"#,
            ]),
            "Four.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Uppercase."}, "finish_reason": "STOP"}]}"#,
                "[DONE]",
            ]),
            "Uppercase.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "Alias."}, "finish_reason": "end"}]}"#,
                "[DONE]",
            ]),
            "Alias.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {}}]}"#,
                r#"{"choices": [{"delta": null}]}"#,
                r#"{"choices": [{"finish_reason": null}]}"#,
                r#"{"choices": [{"delta": {"content": null, "refusal": null}}]}"#,
                r#"{"choices": [{"delta": {"content": "Sparse."}, "finish_reason": "stop"}]}"#,
                "[DONE]",
            ]),
            "Sparse.",
        ),
        (
            Reply::Chunks(&[
                r#"{"choices": [{"delta": {"content": "No choices."}, "finish_reason": "stop"}]}"#,
                r#"{"choices": null, "usage": {"input_tokens": 100, "output_tokens": 10.0}}"#,
                "[DONE]",
            ]),
            "No choices.",
        ),
    ]
    .into_iter()
    .unzip();
    let count = answers.len();
    let model = Model::start(replies).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    for answer in answers {
        let receipt = client.ask(&chat, "Next?").await;
        assert_eq!(receipt["outcome"], "completed");
        assert_eq!(receipt["result"]["final_response"], answer);
        assert_eq!(receipt["result"]["api_calls"], 1);
    }
    assert_eq!(model.requests().len(), count);
}

/// Hermes `test_streamed_refusal_accumulated` and `test_normalize_finish_reason_folds_to_contract`.
/// The paired live refusal transcript also requires empty `session.stats` metadata until an answer finishes.
#[tokio::test]
async fn a_model_that_does_not_want_to_answer_does_not_get_the_question_again() {
    let model = Model::start([
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {"refusal": "I "}}]}"#,
            r#"{"choices": [{"delta": {"refusal": "won't."}}]}"#,
            r#"{"choices": [{"delta": {}, "finish_reason": "stop"}]}"#,
            "[DONE]",
        ]),
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {}, "finish_reason": "content_filter"}]}"#,
            "[DONE]",
        ]),
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {}, "finish_reason": "CONTENT_FILTER"}]}"#,
            "[DONE]",
        ]),
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {"content": "Partial answer."}}]}"#,
            r#"{"choices": [{"delta": {"refusal": "But I won't do the rest."}}]}"#,
            r#"{"choices": [{"delta": {}, "finish_reason": "stop"}]}"#,
            "[DONE]",
        ]),
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {"content": "Usable answer.", "refusal": "No more."}, "finish_reason": "STOP"}]}"#,
            "[DONE]",
        ]),
        Reply::Text(&["Yes."]),
    ])
    .await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    for (question, reason) in [
        ("Bad?", "I won't."),
        ("Worse?", "model declined (content_filter)"),
        ("Uppercase?", "model declined (content_filter)"),
    ] {
        let receipt = client.ask(&chat, question).await;
        assert_eq!(receipt["outcome"], "failed");
        assert_eq!(
            receipt["result"]["failure_reason"],
            "content_policy_blocked"
        );
        assert_eq!(
            receipt["result"]["error"],
            format!("content_policy_blocked: {reason}")
        );
        let stats = client
            .call("session.stats", json!({"session_id": chat}))
            .await["result"]
            .take();
        assert_eq!(stats["model"], "");
        assert_eq!(stats["provider"], "");
        for field in ["context_length", "config_context_length", "context_source"] {
            assert_eq!(stats[field], Value::Null, "{field}");
        }
        assert_eq!(stats["api_calls"], 0);
        assert_eq!(stats["total_tokens"], 0);
    }
    for (question, answer) in [
        ("Mixed?", "Partial answer."),
        ("Together?", "Usable answer."),
    ] {
        let receipt = client.ask(&chat, question).await;
        assert_eq!(receipt["outcome"], "completed");
        assert_eq!(receipt["result"]["final_response"], answer);
        assert_eq!(receipt["result"]["api_calls"], 1);
    }
    // A successful response exposes metadata even when the provider omits token usage.
    let stats = client
        .call("session.stats", json!({"session_id": chat}))
        .await["result"]
        .take();
    assert_eq!(stats["model"], "small");
    assert_eq!(stats["provider"], "custom");
    assert_eq!(stats["context_source"], "provider_usage");
    assert_eq!(stats["api_calls"], 2);
    assert_eq!(stats["total_tokens"], 0);
    assert_eq!(client.ask(&chat, "Good?").await["outcome"], "completed");
    assert_eq!(
        model.last_chat(),
        [
            ("user".to_owned(), "Mixed?".to_owned()),
            ("assistant".to_owned(), "Partial answer.".to_owned()),
            ("user".to_owned(), "Together?".to_owned()),
            ("assistant".to_owned(), "Usable answer.".to_owned()),
            ("user".to_owned(), "Good?".to_owned()),
        ]
    );
    let shown = client.resume(&chat).await;
    assert_eq!(shown["messages"][0]["content"], "Bad?");
    assert_eq!(shown["messages"][0]["display_kind"], "content_refused");
    assert_eq!(shown["messages"][3]["display_kind"], Value::Null);
}

/// `outages.json` has the texts of Hermes. After such a turn, Hermes gives only the new question to the model and to
/// the clients, and counts from the start.
#[tokio::test]
async fn a_chat_that_is_too_large_for_the_server_starts_new() {
    let too_large = Reply::Refused(StatusCode::PAYLOAD_TOO_LARGE, "Request entity too large");
    let no_count = Reply::Refused(StatusCode::BAD_REQUEST, "unknown field stream_options");
    let model = Model::start([
        no_count,
        Reply::Text(&["Four."]),
        too_large,
        Reply::Text(&["Six."]),
    ])
    .await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.ask(&chat, "A long question").await;
    let refused = client.ask(&chat, "Next?").await;
    assert_eq!(refused["result"]["failure_reason"], "context_overflow");
    let answered = client.ask(&chat, "Again?").await;
    assert_eq!(answered["result"]["final_response"], "Six.");
    assert_eq!(model.last_chat(), [("user".into(), "Again?".into())]);
    // The new chat does not know that the server refused to count the tokens.
    let requests = model.requests();
    let counts = |request: &Value| request["stream_options"]["include_usage"] == true;
    let counts: Vec<_> = requests.iter().map(counts).collect();
    assert_eq!(counts, [true, false, false, true]);
    let shown = client.resume(&chat).await["messages"].take();
    let shown = shown.as_array().unwrap().iter();
    let shown: Vec<_> = shown
        .map(|message| (&message["role"], &message["content"]))
        .collect();
    assert_eq!(
        json!(shown),
        json!([["user", "Again?"], ["assistant", "Six."]])
    );
    let stats = client
        .call("session.stats", json!({"session_id": chat}))
        .await;
    assert_eq!(stats["result"]["api_calls"], 1, "{stats}");
}

/// The case of `test_stream_usage_rejected_before_deltas_retries` in Hermes.
#[tokio::test]
async fn a_server_that_does_not_count_tokens_gets_the_request_without_the_option() {
    let refused = Reply::Refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "Extra inputs are not permitted: stream_options",
    );
    let model = Model::start([refused, Reply::Text(&["One."]), Reply::Text(&["Two."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    for answer in ["One.", "Two."] {
        let receipt = client.ask(&chat, "Next?").await;
        assert_eq!(receipt["result"]["final_response"], answer);
        assert_eq!(receipt["result"]["api_calls"], 1);
    }
    let options: Vec<_> = model
        .requests()
        .iter()
        .map(|request| request["stream_options"].clone())
        .collect();
    assert_eq!(
        options,
        [json!({"include_usage": true}), Value::Null, Value::Null]
    );
}

/// The case of `test_a_killed_oneshot_client_stops_its_running_turn` in Hermes.
#[tokio::test]
async fn the_turn_of_one_question_stops_when_its_last_client_goes_away() {
    let stuck = || Reply::Stuck("Wait");
    let model = Model::start([stuck(), stuck(), stuck(), Reply::Text(&["Done."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let mut turns = Vec::new();
    for (request_id, source) in [("typed", "cli"), ("single", "oneshot"), ("seen", "oneshot")] {
        let chat = client.new_chat_of(request_id, source).await;
        let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
        let accepted = client.call("prompt.submit", message).await;
        client.event_of_type("message.delta").await;
        turns.push((chat, accepted["result"]["admission_id"].clone()));
    }
    let [typed, single, seen] = turns.as_slice() else {
        unreachable!("there are three turns")
    };
    let finished = client.new_chat_of("finished", "oneshot").await;
    let finished_receipt = client.ask(&finished, "Hello?").await;
    assert_eq!(finished_receipt["outcome"], "completed");
    let finished_messages = client.resume(&finished).await["messages"].take();
    let mut viewer = gateway.connect().await;
    viewer.resume(&seen.0).await;
    let mut other = gateway.connect().await;
    drop(client);

    let stopped = other.receipt_at_the_end(&single.0, &single.1).await;
    assert_eq!(stopped["outcome"], "interrupted");
    assert_eq!(stopped["result"]["final_response"], "Wait");
    assert_eq!(
        other
            .receipt(&finished, &finished_receipt["admission_id"])
            .await,
        finished_receipt
    );
    let shown = other.resume(&finished).await;
    assert_eq!(shown["running"], false);
    assert_eq!(shown["messages"], finished_messages);
    // A person can come back to a chat, and the other question still has a client.
    for turn in [typed, seen] {
        assert_eq!(other.receipt(&turn.0, &turn.1).await["status"], "started");
    }
    drop(viewer);
    let stopped = other.receipt_at_the_end(&seen.0, &seen.1).await;
    assert_eq!(stopped["outcome"], "interrupted");
}

/// The cases of `test_authority_connection.py` in Hermes.
#[tokio::test]
async fn a_client_can_end_only_its_own_subscription() {
    let model = Model::start([Reply::Stuck("Wait")]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let mut other = gateway.connect().await;
    let chat = client.new_chat().await;
    let second_chat = client.new_chat_of("request-2", "cli").await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    client.call("prompt.submit", message).await;
    client.event_of_type("message.delta").await;

    let token = |shown: &Value| shown["subscription_id"].as_str().unwrap().to_owned();
    let detach = |chat: &str, token: &str| json!({"session_id": chat, "subscription_id": token});
    let first = token(&client.resume(&chat).await);
    assert_eq!(
        token(&client.resume(&chat).await),
        first,
        "a client has one subscription for a chat"
    );
    let left = client.call("session.detach", detach(&chat, &first)).await;
    assert_eq!(
        left["result"],
        json!({"session_id": chat, "subscription_id": first, "detached": true})
    );
    let again = json!({"session_id": chat, "input_id": "b", "text": "Hello?"});
    let refused = client.call("prompt.submit", again).await;
    assert_eq!(refused["error"]["message"], "permission_denied");

    let shown = client.resume(&chat).await;
    assert_eq!(shown["running"], true, "the turn goes on without a client");
    let now = token(&shown);
    assert_ne!(now, first);
    let of_other = token(&other.resume(&chat).await);
    for (chat, token) in [
        (&chat, &first),
        (&second_chat, &now),
        (&chat, &of_other),
        (&"local-0".to_owned(), &now),
    ] {
        let answer = client.call("session.detach", detach(chat, token)).await;
        assert_eq!(
            answer["result"],
            json!({"session_id": chat, "subscription_id": token, "detached": false})
        );
    }
    for wrong in [json!([chat]), detach(&chat, "")] {
        let answer = client.call("session.detach", wrong).await;
        assert_eq!(answer["error"]["data"]["reason"], "invalid_params");
    }
    // Both clients still get the events.
    let stop = json!({"session_id": chat, "execution_generation": 1});
    client.call("session.interrupt", stop).await;
    for watcher in [&mut client, &mut other] {
        let end = watcher.event_of_type("message.complete").await;
        assert_eq!(
            (&end["outcome"], &end["status"]),
            (&"cancelled".into(), &"interrupted".into())
        );
    }
}

#[tokio::test]
async fn the_clients_get_the_numbers_of_tokens() {
    let model = Model::start([
        Reply::Chunks(&[
            r#"{"choices": [{"delta": {"content": "One, "}, "finish_reason": "length"}]}"#,
        ]),
        Reply::Text(&["two."]),
    ])
    .await;
    let gateway = Gateway::start_with(&model, "home", "context_length: 1000\n", &[]).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    client.call("prompt.submit", message).await;
    // The first numbers come before the answer is complete.
    let first = client.event_of_type("session.usage").await;
    assert_eq!(
        (&first["api_calls"], &first["total_tokens"]),
        (&0.into(), &0.into())
    );
    client.event_of_type("message.delta").await;
    let last = client.event_of_type("session.usage").await;
    let end = client.event_of_type("message.complete").await;
    assert_eq!(end["usage"], last["usage"]);
    for (name, value) in [
        ("total", 110),
        ("prompt", 100),
        ("input", 60),
        ("cache_hit_pct", 40),
        ("context_max", 1000),
    ] {
        assert_eq!(end["usage"][name], value, "{name}");
    }

    let stats = client
        .call("session.stats", json!({"session_id": chat}))
        .await["result"]
        .take();
    let mut of_event = last;
    of_event.as_object_mut().unwrap().remove("usage");
    assert_eq!(stats, of_event);
    assert_eq!(stats["cache_read_tokens"], 40);
    assert_eq!(stats["config_context_length"], 1000);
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
    // The same text can be written in another way.
    let escaped = format!(
        r#"{{"method":"prompt.submit","params":{{"session_id":"{chat}","input_id":"a","text":"\u0048ello?"}}}}"#
    );
    let third = client.call_raw(&escaped).await;
    assert_eq!(third["result"], second["result"]);

    let mut for_model = message("Hello?");
    for_model["api_text"] = "[voice] Hello?".into();
    let mut finite = message("Hello?");
    finite["finite"] = true.into();
    for changed in [message("Something else"), for_model, finite] {
        let refused = client.call("prompt.submit", changed).await;
        assert_eq!(refused["error"]["data"]["reason"], "admission_conflict");
    }
    assert_eq!(model.requests().len(), 1);
}

/// The cases of `test_local_create_alias_retry.py` in Hermes for the options that this port has.
#[tokio::test]
async fn a_request_for_a_chat_that_is_sent_again_must_be_the_same() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let first = json!({"request_id": "a", "model": "large"});
    let made = client.call("session.create", first.clone()).await;
    for (more, changed) in [
        (json!({}), None),
        (json!({"source": "cli"}), None),
        (json!({"model": "small"}), Some("model")),
        (
            json!({"source": "oneshot", "cwd": "/"}),
            Some("cwd, source"),
        ),
    ] {
        let mut request = first.clone();
        let more = more.as_object().unwrap().clone();
        request.as_object_mut().unwrap().extend(more);
        let answer = client.call("session.create", request).await;
        let Some(changed) = changed else {
            assert_eq!(answer["result"]["session_id"], made["result"]["session_id"]);
            continue;
        };
        assert_eq!(answer["error"]["message"], "invalid_params");
        assert_eq!(answer["error"]["data"]["field"], "request_id");
        assert_eq!(
            answer["error"]["data"]["detail"],
            format!("a resumed request_id must carry the same frozen request; changed: {changed}")
        );
    }
}

/// The case of `test_exact_create_retry_after_an_env_rotation_returns_the_original_session` in Hermes.
#[tokio::test]
async fn an_exact_chat_retry_keeps_its_route_after_env_rotation() {
    for selected_model in [None, Some("large")] {
        let original = Model::start([
            Reply::Text(&["Original."]),
            Reply::Text(&["Still original."]),
        ])
        .await;
        let rotated = Model::start([Reply::Text(&["Rotated."])]).await;
        let gateway = Gateway::start(&original).await;
        std::fs::write(
            gateway.home().join("config.yaml"),
            "model:\n  provider: custom\n  default: small\n  base_url: ${FROZEN_BASE_URL}\n  api_key: secret-1\n",
        )
        .unwrap();
        let environment = gateway.home().join(".env");
        std::fs::write(
            &environment,
            format!("FROZEN_BASE_URL={}\n", original.base_url()),
        )
        .unwrap();
        let mut client = gateway.connect().await;
        let mut request = json!({"request_id": "original", "source": "cli"});
        if let Some(model) = selected_model {
            request["model"] = model.into();
        }
        let first = client.call("session.create", request.clone()).await;
        let chat = first["result"]["session_id"].as_str().unwrap();
        assert_eq!(
            client.ask(chat, "First?").await["result"]["final_response"],
            "Original."
        );
        std::fs::write(
            &environment,
            format!("FROZEN_BASE_URL={}\n", rotated.base_url()),
        )
        .unwrap();
        let mut retrying = gateway.connect().await;
        let retried = retrying.call("session.create", request.clone()).await;
        assert_eq!(retried["result"]["session_id"], chat);
        assert_eq!(
            client.ask(chat, "Again?").await["result"]["final_response"],
            "Still original."
        );
        request["request_id"] = "rotated".into();
        let created = client.call("session.create", request).await;
        let new_chat = created["result"]["session_id"].as_str().unwrap();
        assert_ne!(new_chat, chat);
        assert_eq!(
            client.ask(new_chat, "New?").await["result"]["final_response"],
            "Rotated."
        );
        let requests = original.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(rotated.requests().len(), 1);
        for request in &requests {
            assert_eq!(request["model"], selected_model.unwrap_or("small"));
        }
    }
}

#[tokio::test]
async fn the_model_gets_a_message_without_the_space_around_it() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.ask(&chat, "\n Hello? \n").await;
    assert_eq!(
        model.last_chat(),
        [("user".to_owned(), "Hello?".to_owned())]
    );
}

/// Hermes reads `.env` first too.
#[tokio::test]
async fn a_gateway_that_cannot_start_does_not_end_another_one() {
    let model = Model::start([Reply::Text(&["Here."])]).await;
    let gateway = Gateway::start_with(&model, "home", "", &["--sessions-only"]).await;
    std::fs::create_dir(gateway.home().join(".env")).unwrap();
    let (exit_code, _) = output_of(command_with_umask(gateway.home(), "022", true)).await;
    assert_eq!(exit_code, Some(1));
    assert_eq!(gateway.identity().await["state"], "ready");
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
    let limit = json!({"request_id": "b", "source": "cli", "max_turns": 5});
    let refused = client.call("session.create", limit).await;
    assert_eq!(refused["error"]["code"], 4001);
    assert_eq!(refused["error"]["message"], "invalid_params");
    let fields = &refused["error"]["data"]["fields"];
    assert_eq!(*fields, json!(["max_turns"]));
    let missing = client
        .call("session.resume", json!({"session_id": "local-0"}))
        .await;
    assert_eq!(missing["error"]["message"], "not_found");

    let mut other = gateway.connect().await;
    let message = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    let refused = other.call("prompt.submit", message).await;
    assert_eq!(refused["error"]["data"]["field"], "subscription");
}

/// The task: `test_approval_boundary.py` of Hermes runs, and its client allows the hooks of the settings. ferrmes has no
/// hooks yet (ferrmes-1ca.11), so it takes this only when there are none.
#[tokio::test]
async fn a_client_can_allow_hooks_when_there_are_none() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let request = |accept| json!({"source": "cli", "accept_hooks": accept});
    let made = client.call("session.create", request(json!(true))).await;
    assert!(made["result"]["session_id"].is_string(), "{made}");
    let refused = client.call("session.create", request(json!("yes"))).await;
    assert_eq!(refused["error"]["data"]["field"], "accept_hooks");
    assert_eq!(refused["error"]["data"]["detail"], "must be a boolean");

    let config = gateway.home().join("config.yaml");
    let mut settings = std::fs::read_to_string(&config).unwrap();
    settings.push_str("\nhooks: {pre_tool_call: [{command: ./guard}]}\n");
    std::fs::write(&config, settings).unwrap();
    let refused = client.call("session.create", request(json!(true))).await;
    assert_eq!(refused["error"]["data"]["fields"], json!(["accept_hooks"]));
}

/// The texts of `_resolve_toolsets` in `gateway/session_policy.py` of Hermes.
#[tokio::test]
async fn a_chat_gets_only_known_groups_of_tools() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    for (toolsets, why) in [
        (json!("file"), "must be a list of toolset names, got str"),
        (
            json!(["file", "file_tools"]),
            "unknown or invalid toolset name: 'file_tools'",
        ),
    ] {
        let request = json!({"request_id": "a", "source": "cli", "toolsets": toolsets});
        let refused = client.call("session.create", request).await["error"].take();
        assert_eq!(refused["code"], 4001);
        assert_eq!(refused["message"], "invalid_params");
        assert_eq!(refused["data"]["field"], "toolsets");
        assert_eq!(refused["data"]["detail"], why);
    }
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

/// The task: the system text is that of Hermes with its `SOUL.md`. `_ensure_default_soul_md` in `hermes_cli/config.py`
/// writes the file into a new home, so that the person can change it.
#[tokio::test]
async fn a_new_home_gets_the_soul_of_hermes() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let soul = std::fs::read_to_string(gateway.home().join("SOUL.md")).unwrap();
    assert_eq!(soul, ferrmes_prompt::DEFAULT_SOUL_MD);
}

/// `test_private_control_peer_mints_profile_bound_ticket` in `tests/gateway/test_runtime_bootstrap.py` of Hermes.
#[tokio::test]
async fn the_control_socket_gives_a_ticket_only_for_its_own_profile() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let request = gateway.ticket_request().await;
    let reply = gateway.control(&request).await;
    assert_eq!(reply["ok"], true, "{reply}");
    let identity = gateway.identity().await;
    assert_eq!(reply["result"]["instance_id"], identity["instance_id"]);
    let ticket = reply["result"]["ticket"].as_str();
    let origin = identity["api_origin"].as_str().unwrap();
    assert!(Client::open(origin, ticket, &[]).await.is_ok());
    for (field, value) in [
        ("instance_id", "old"),
        ("profile_id", "/wrong"),
        ("subject", "admin"),
    ] {
        let mut invalid = request.clone();
        invalid["params"][field] = value.into();
        assert_eq!(gateway.control(&invalid).await["ok"], false, "{field}");
    }
    let mut from_browser = request;
    from_browser["origin"] = "http://browser".into();
    assert_eq!(gateway.control(&from_browser).await["ok"], false);
}

/// The texts of `_session_ticket` and `TicketStore.mint` in Hermes. `hermes` compares some of them.
#[tokio::test]
async fn a_refused_ticket_has_the_reason_of_hermes() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let request = gateway.ticket_request().await;
    let mut refused = Vec::new();
    for (field, value, reason) in [
        ("instance_id", "another", "stale runtime instance"),
        ("profile_id", "/wrong", "bootstrap binding rejected"),
        ("purpose", "worker", "bootstrap binding rejected"),
        // A gateway that restarts cannot give a ticket later.
        ("restart_wait", "wait", "invalid bootstrap parameters"),
        ("more", "x", "invalid bootstrap parameters"),
    ] {
        let mut changed = request.clone();
        changed["params"][field] = value.into();
        refused.push((changed, reason));
    }
    for (field, value) in [("protocol", 2.into()), ("more", Value::Null)] {
        let mut changed = request.clone();
        changed[field] = value;
        refused.push((changed, "invalid bootstrap envelope"));
    }
    for (request, reason) in refused {
        let error = gateway.control(&request).await["error"].take();
        assert_eq!(error, format!("PermissionError: {reason}"), "{request}");
    }
    let mut with_defaults = request;
    with_defaults["params"]["scope"] = "profile".into();
    with_defaults["params"]["restart_wait"] = "refuse".into();
    assert_eq!(gateway.control(&with_defaults).await["ok"], true);
}

/// The parts about the ticket, the origin and the host in
/// `test_native_http_grants_are_single_use_and_bound_to_daemon` (`tests/gateway/test_native_http_auth.py`) and
/// `test_owner_serves_existing_routes_and_ws_without_signal_ownership` (`tests/gateway/test_runtime_api.py`) of Hermes.
/// This gateway has only the WebSocket.
#[tokio::test]
async fn a_ticket_opens_one_connection_and_no_web_page_can_use_it() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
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
    let first = ticket().await;
    assert!(!is_refused(Some(&first), &[]).await);
    assert!(is_refused(Some(&first), &[]).await);
    assert!(is_refused(Some("invalid"), &[]).await);
    for page in ["https://evil.example", "", "null"] {
        assert!(is_refused(Some(&ticket().await), &[("origin", page)]).await);
    }
    assert!(is_refused(Some(&ticket().await), &[("host", "attacker.invalid")]).await);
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
    assert_eq!(
        unknown["supported_verbs"],
        json!([
            "active-work",
            "identify",
            "reconcile-platforms",
            "relay-link",
            "reload-plugins",
            "rescan-profiles",
            "status"
        ])
    );

    // Hermes gives this answer too when it has no connector.
    let links = gateway
        .control(&json!({"protocol": 1, "verb": "relay-link", "params": {"action": "status"}}))
        .await;
    let none = json!({"ok": true, "managed_by": "connector",
        "portal_url": "https://portal.nousresearch.com/agents", "platforms": []});
    assert_eq!(links["result"], none);

    let found = std::fs::metadata(gateway.socket_path()).unwrap();
    assert_eq!(found.permissions().mode() & 0o777, 0o600);
}

/// Hermes goes through its chats in the order in which they began.
#[tokio::test]
async fn the_running_work_has_the_order_of_the_chats() {
    const CHATS: usize = 6;
    let model = Model::start((0..CHATS).map(|_| Reply::Stuck("Well"))).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let mut names = Vec::new();
    for number in 0..CHATS {
        let chat = client.new_chat_of(&number.to_string(), "cli").await;
        let question = json!({"session_id": chat, "submission_id": "1", "text": "Hello?"});
        client.call("prompt.submit", question).await;
        client.event_of_type("message.delta").await;
        names.push(json!(format!("agent:main:local:dm:{chat}")));
    }
    let request = json!({"protocol": 1, "verb": "active-work"});
    let work = gateway.control(&request).await["result"]["active_work"].take();
    let work = work.as_array().unwrap().iter();
    assert_eq!(
        work.map(|unit| unit["session"].clone()).collect::<Vec<_>>(),
        names
    );
}

/// As `test_hosted_observation_bounded.py` in Hermes: a client must not take a part of an answer for all of it.
#[tokio::test]
async fn an_answer_that_is_too_long_for_the_control_socket_is_refused() {
    let model = Model::start([Reply::Stuck("Well")]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let params = json!({
        "request_id": "1", "source": "cli", "cwd": "/", "model": "m".repeat(600_000),
    });
    let chat = client.call("session.create", params).await["result"]["session_id"].take();
    let question = json!({"session_id": chat, "submission_id": "1", "text": "Hello?"});
    client.call("prompt.submit", question).await;
    client.event_of_type("message.delta").await;
    let refusal = json!({
        "ok": false, "error": "response_too_large", "code": "response_too_large", "limit": 524_288,
        "protocol": 1,
    });
    let long = "x".repeat(200);
    for (id, comes_back) in [("x", true), (long.as_str(), false)] {
        let mut expected = refusal.clone();
        if comes_back {
            expected["id"] = id.into();
        }
        let request = json!({"protocol": 1, "id": id, "verb": "active-work"});
        assert_eq!(gateway.control(&request).await, expected);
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
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());
    assert!(!socket.exists());
    assert!(!gateway.home().join("gateway.sock.path").exists());
}

#[tokio::test]
async fn the_files_of_a_killed_gateway_do_not_stop_a_new_one() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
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
    // Nobody planned this stop, so whoever watches the gateway has to start it again.
    assert_eq!(gateway.wait().await.code(), Some(1));
    assert!(!gateway.home().join("gateway.sock").exists());
    assert!(!gateway.home().join("gateway.pid").exists());
    assert_eq!(gateway.state()["gateway_state"], "running");
}

/// `test_idle_auto_started_gateway_exits_and_publishes_why` in `tests/gateway/test_unmanaged_idle_exit.py` of Hermes.
/// On a busy computer the gateway can end before a test sees its socket, so this test waits only for the end.
#[tokio::test]
async fn an_idle_gateway_that_a_client_started_ends_and_says_why() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.2}\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    let process = command(&home).arg("--idle-exit").spawn().unwrap();
    let mut gateway = Gateway::of(root, home, process);
    assert!(gateway.wait().await.success());
    let reason = "auto-started gateway idle for 0s (gateway.unmanaged_idle_exit_seconds)";
    assert_eq!(gateway.state()["exit_reason"], reason);
    let log = std::fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    for line in [
        "exits after 0s with no clients, adapters, cron/kanban work or admissions (gateway.unmanaged_idle_exit_seconds)",
        &format!("Exiting: {reason}; the next client starts a fresh gateway"),
    ] {
        assert!(log.contains(line), "{log}");
    }
}
/// `attached_client` in `gateway/run_idle_exit.py` of Hermes, with a real client.
#[tokio::test]
async fn a_connected_client_keeps_an_idle_gateway_up_until_it_leaves() {
    let model = Model::start([Reply::Text(&["Yes."])]).await;
    let config = "gateway: {unmanaged_idle_exit_seconds: 0.3}\n";
    let mut gateway = Gateway::start_with(&model, "home", config, &["--idle-exit"]).await;
    let mut client = gateway.connect().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let chat = client.new_chat().await;
    assert_eq!(client.ask(&chat, "Hello?").await["outcome"], "completed");
    drop(client);
    assert!(gateway.wait().await.success());
}

#[tokio::test]
async fn a_gateway_of_a_supervisor_does_not_end_when_nobody_uses_it() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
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
    gateway.wait_for_the_start().await;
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

/// Intent: Beads ferrmes-tzw.1.1 / ferrmes-mma.48 — `runtime.describe` returns the Forged Rust
/// ferrmes skin when `display.skin` is default/unset, and honors an explicit user `skins/*.yaml`.
#[tokio::test]
async fn runtime_describe_returns_forged_rust_skin_and_honors_user_skin() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let reply = client.call("runtime.describe", json!({})).await;
    let skin = &reply["result"]["skin"];
    assert_eq!(skin["name"], "default");
    assert_eq!(skin["branding"]["agent_name"], "ferrmes");
    assert_eq!(
        skin["branding"]["tagline"],
        "❖ ferrmes · Autonomous AI agent"
    );
    assert_eq!(skin["branding"]["prompt_symbol"], "▸");
    assert_eq!(skin["tool_prefix"], "│");
    assert_eq!(skin["help_header"], "❖ ferrmes Commands");
    assert_eq!(skin["colors"]["banner_title"], "#F06A3E");
    assert_eq!(skin["light_colors"]["banner_title"], "#B83B18");
    assert!(skin["banner_logo"].as_str().unwrap().contains("███████╗"));
    assert!(skin["banner_hero"].as_str().unwrap().contains("26  55.845"));
    let serialized = serde_json::to_string(skin).unwrap();
    assert!(!serialized.contains("Hermes"), "skin leaked Hermes");
    assert!(
        !serialized.to_ascii_lowercase().contains("nous"),
        "skin leaked Nous"
    );

    // Explicit user skin override via config.yaml + skins/<name>.yaml
    let custom_dir = gateway.home().join("skins");
    std::fs::create_dir_all(&custom_dir).unwrap();
    std::fs::write(
        custom_dir.join("forge-custom.yaml"),
        "name: forge-custom\ncolors:\n  banner_title: '#112233'\nbranding:\n  agent_name: CustomAgent\n",
    )
    .unwrap();
    let cfg_path = gateway.home().join("config.yaml");
    let mut cfg = std::fs::read_to_string(&cfg_path).unwrap_or_default();
    cfg.push_str("\ndisplay:\n  skin: forge-custom\n");
    std::fs::write(&cfg_path, cfg).unwrap();

    let custom_reply = client.call("runtime.describe", json!({})).await;
    let custom_skin = &custom_reply["result"]["skin"];
    assert_eq!(custom_skin["name"], "forge-custom");
    assert_eq!(custom_skin["colors"]["banner_title"], "#112233");
    assert_eq!(custom_skin["branding"]["agent_name"], "CustomAgent");
}

/// Intent: `ferrmes-l3j.42` and `ferrmes-9xd` — starting the gateway with a broken `config.yaml`,
/// a valid `backups/config/config.yaml.good.*`, and a broken administrator `config.yaml` logs the
/// administrator file warning into `agent.log` and applies the good copy's `unmanaged_idle_exit_seconds`.
#[tokio::test]
async fn broken_config_and_broken_managed_file_log_warning_and_recover_good_copy() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let managed = dir.path().join("managed");
    let backups = home.join("backups/config");
    std::fs::create_dir_all(&backups).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::write(home.join("config.yaml"), "agent: [\n").unwrap();
    std::fs::write(
        backups.join("config.yaml.good.20260101-000002"),
        "gateway:\n  unmanaged_idle_exit_seconds: 120\n",
    )
    .unwrap();
    std::fs::write(managed.join("config.yaml"), "model: [\n").unwrap();

    let stderr_path = dir.path().join("stderr.log");
    let mut command = kit::command_with_umask(&home, "022", true);
    command
        .arg("--idle-exit")
        .env("HERMES_MANAGED_DIR", &managed)
        .stderr(std::fs::File::create(&stderr_path).unwrap());
    let process = command.spawn().unwrap();
    let mut gateway = Gateway::of(dir, home.clone(), process);
    assert!(gateway.opens_its_socket().await);
    gateway.wait_for_the_start().await;
    gateway.send_signal(rustix::process::Signal::TERM);
    let _ = gateway.wait().await;

    let agent_log = std::fs::read_to_string(home.join("logs/agent.log")).unwrap();
    let stderr_log = std::fs::read_to_string(&stderr_path).unwrap();
    assert!(
        agent_log.contains("IGNORING this managed file"),
        "expected broken managed config warning in agent.log, got:\n{agent_log}"
    );
    assert!(
        agent_log.contains("120s"),
        "expected good copy idle-exit (120s) in agent.log, got:\n{agent_log}"
    );
    assert!(
        stderr_log
            .lines()
            .any(|line| line.starts_with("managed scope: failed to parse ")
                && line.contains("IGNORING this managed file")),
        "expected bare pre-log broken managed warning on stderr, got:\n{stderr_log}"
    );
    assert!(
        stderr_log
            .lines()
            .any(|line| line.contains("WARNING hermes_cli.managed_scope:")
                && line.contains("IGNORING this managed file")),
        "expected formatted broken managed warning on stderr, got:\n{stderr_log}"
    );
}

/// Intent: `ferrmes-l3j.42` and `ferrmes-9xd` — when `config.yaml` is broken and no good backup
/// copy exists, the administrator's `config.yaml` still applies.
#[tokio::test]
async fn broken_config_without_good_copy_still_applies_admin_settings() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let managed = dir.path().join("managed");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::write(home.join("config.yaml"), "agent: [\n").unwrap();
    std::fs::write(
        managed.join("config.yaml"),
        "gateway:\n  unmanaged_idle_exit_seconds: 95\n",
    )
    .unwrap();

    let mut command = kit::command(&home);
    command
        .arg("--idle-exit")
        .env("HERMES_MANAGED_DIR", &managed);
    let process = command.spawn().unwrap();
    let mut gateway = Gateway::of(dir, home.clone(), process);
    assert!(gateway.opens_its_socket().await);
    gateway.wait_for_the_start().await;
    gateway.send_signal(rustix::process::Signal::TERM);
    let _ = gateway.wait().await;

    let agent_log = std::fs::read_to_string(home.join("logs/agent.log")).unwrap();
    assert!(
        agent_log.contains("95s"),
        "expected administrator idle-exit (95s) in agent.log, got:\n{agent_log}"
    );
}

/// Intent: `ferrmes-9xd` — an administrator `config.yaml` (bare `model:`) and `.env` override apply
/// to a new chat through `Config::read` while preserving the user's `base_url` and `provider`.
#[tokio::test]
async fn admin_overlay_applies_to_new_chat_and_model_request() {
    let model = Model::start([Reply::Text(&["Admin reply."])]).await;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let managed = dir.path().join("managed");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::write(
        home.join("config.yaml"),
        format!(
            "model:\n  default: user-model\n  provider: custom\n  base_url: \"{}\"\n  api_key: \"${{API_TOKEN}}\"\n",
            model.base_url()
        ),
    )
    .unwrap();
    std::fs::write(home.join(".env"), "API_TOKEN=user-synthetic-token\n").unwrap();
    std::fs::write(
        managed.join("config.yaml"),
        "model: admin-model\ndatabase:\n  journal_mode: delete\n",
    )
    .unwrap();
    std::fs::write(managed.join(".env"), "API_TOKEN=admin-synthetic-token\n").unwrap();

    let mut command = kit::command(&home);
    command.env("HERMES_MANAGED_DIR", &managed);
    let process = command.spawn().unwrap();
    let mut gateway = Gateway::of(dir, home.clone(), process);
    assert!(gateway.opens_its_socket().await);
    gateway.wait_for_the_start().await;

    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "Hello?").await;
    assert_eq!(receipt["outcome"], "completed");

    let requests = model.requests();
    let authorizations = model.headers("authorization");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["model"], "admin-model");
    assert_eq!(
        authorizations[0].as_deref(),
        Some("Bearer admin-synthetic-token")
    );

    gateway.send_signal(rustix::process::Signal::TERM);
    let _ = gateway.wait().await;

    // SQLite header bytes 18..20 are [1, 1] for rollback journal (`delete`) and [2, 2] for WAL.
    let header = std::fs::read(home.join("state.db")).unwrap();
    assert_eq!(
        &header[18..20],
        &[1, 1],
        "expected managed database.journal_mode=delete on state.db"
    );
}

/// Intent: `ferrmes-l3j.38` — matches Hermes v1.0.8 warning emission across startup and two new
/// chats: bare `stderr` lines before logging starts (including the once-per-process discarded
/// nested model key warning), one formatted `hermes_cli.config` line on `stderr` after the log
/// opens, and no new line for the first or the second chat (Hermes v1.0.8 measured delta between
/// chat 1 and chat 2 is 0; plain unset `${NAME}` emits 0 lines; the lines in `agent.log` are
/// checked by `the_log_has_the_lines_of_hermes`).
#[tokio::test]
async fn config_ref_warnings_log_once_across_two_new_chats() {
    let model = Model::start([Reply::Text(&["One."]), Reply::Text(&["Two."])]).await;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.yaml"),
        format!(
            "model:\n  default:\n    model: small\n    temperature: 0.5\n  provider: custom\n  base_url: \"{}\"\n  api_key: synthetic-key\nnotes:\n  missing_env: \"${{env:MISSING_REF}}\"\n  vault_ref: \"${{vault:SECRET_REF}}\"\n  plain_missing: \"${{PLAIN_MISSING}}\"\n",
            model.base_url()
        ),
    )
    .unwrap();

    let stderr_path = dir.path().join("stderr.log");
    let mut command = kit::command_with_umask(&home, "022", true);
    command.stderr(std::fs::File::create(&stderr_path).unwrap());
    let process = command.spawn().unwrap();
    let mut gateway = Gateway::of(dir, home.clone(), process);
    assert!(gateway.opens_its_socket().await);
    gateway.wait_for_the_start().await;

    let env_pat = "Config ref '${env:MISSING_REF}': MISSING_REF is not set (check ~/.hermes/.env); keeping the literal placeholder";
    let vault_pat = "Config ref '${vault:SECRET_REF}' uses source 'vault' which is not resolvable in config.yaml";
    let discarded_pat = "config.yaml: unsupported model.default.temperature is discarded when normalizing the model ID; move it to model.temperature if intended";

    let mut client = gateway.connect().await;
    let _first = client.new_chat().await;
    // Count formatted lines on stderr (written synchronously before the reply, only after
    // reset_expanded_cache) so there is no race with the background agent.log writer thread.
    let fmt_env = format!("WARNING hermes_cli.config: {env_pat}");
    let fmt_vault = format!("WARNING hermes_cli.config: {vault_pat}");
    let stderr_after_1 = std::fs::read_to_string(&stderr_path).unwrap();
    let env_after_1 = stderr_after_1.matches(&fmt_env).count();
    let vault_after_1 = stderr_after_1.matches(&fmt_vault).count();
    assert_eq!(
        env_after_1, 1,
        "expected 1 formatted env-ref warning on stderr after chat 1:\n{stderr_after_1}"
    );
    assert_eq!(
        vault_after_1, 1,
        "expected 1 formatted vault-ref warning on stderr after chat 1:\n{stderr_after_1}"
    );

    let _second = client.new_chat().await;
    gateway.send_signal(rustix::process::Signal::TERM);
    let _ = gateway.wait().await;

    let agent_log = std::fs::read_to_string(home.join("logs/agent.log")).unwrap();
    let stderr_log = std::fs::read_to_string(&stderr_path).unwrap();
    // Hermes v1.0.8 adds 0 new Config ref warnings on the second chat (cached load_user_config_effective).
    assert_eq!(
        stderr_log.matches(&fmt_env).count(),
        env_after_1,
        "second chat must add 0 env-ref warnings on stderr:\n{stderr_log}"
    );
    assert_eq!(
        stderr_log.matches(&fmt_vault).count(),
        vault_after_1,
        "second chat must add 0 vault-ref warnings on stderr:\n{stderr_log}"
    );
    assert!(
        stderr_log.lines().any(|line| line == env_pat),
        "expected bare pre-log env-ref warning on stderr:\n{stderr_log}"
    );
    assert!(
        stderr_log.lines().any(|line| line.starts_with(vault_pat)),
        "expected bare pre-log vault-ref warning on stderr:\n{stderr_log}"
    );
    assert_eq!(
        stderr_log
            .lines()
            .filter(|&line| line == discarded_pat)
            .count(),
        1,
        "expected 1 bare pre-log discarded model key warning on stderr:\n{stderr_log}"
    );
    assert!(
        !agent_log.contains(discarded_pat),
        "discarded model key warning must not repeat in agent.log:\n{agent_log}"
    );
    assert!(
        !agent_log.contains("PLAIN_MISSING") && !stderr_log.contains("PLAIN_MISSING"),
        "plain unset ${{NAME}} must not warn"
    );
}
