//! Runs the program as the `hermes` command runs it, with a model server that follows a script.

mod chats;
mod hermes;
mod kit;
mod saved;

use std::{os::unix::fs::PermissionsExt, time::Duration};

use axum::http::StatusCode;
use kit::{
    A_MOMENT, Client, End, Gateway, Model, Reply, command, command_with_umask, output_of, soon,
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
    gateway.wait_for_the_socket().await;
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
    let offsets: Vec<_> = events[5..8]
        .iter()
        .map(|(_, part)| part["offset"].clone())
        .collect();
    assert_eq!(offsets, [0, 7, 10]);
    assert_eq!(events[10].1["text"], "Grün 😀 is a color.");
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

/// Hermes `test_zero_char_partial_stream_retries_instead_of_empty_stub`,
/// `test_sse_connection_lost_retried_as_transient`, and `test_backoff_is_exponential`.
#[tokio::test]
async fn a_problem_that_can_pass_is_tried_again() {
    let busy = || Reply::Refused(StatusCode::TOO_MANY_REQUESTS, "slow down");
    for first in [
        busy(),
        Reply::CutOff(""),
        Reply::Disconnected(""),
        Reply::Disconnected(" \n"),
        Reply::Chunks(&[r#"{"error": {"message": "Network connection lost."}}"#]),
    ] {
        let model = Model::start([first, Reply::Text(&["Now."]), busy(), busy(), busy()]).await;
        let gateway = Gateway::start(&model).await;
        let mut client = gateway.connect().await;
        let chat = client.new_chat().await;
        let receipt = client.ask(&chat, "Hello?").await;
        assert_eq!(receipt["result"]["final_response"], "Now.");
        assert_eq!(receipt["result"]["api_calls"], 1);
        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0]["messages"],
            json!([{"role": "user", "content": "Hello?"}])
        );
        assert_eq!(requests[1]["messages"], requests[0]["messages"]);
        assert_eq!(requests[1]["max_tokens"], Value::Null);

        let receipt = client.ask(&chat, "Again?").await;
        assert_eq!(receipt["outcome"], "failed");
        assert_eq!(receipt["result"]["failure_reason"], "rate_limit");
        assert_eq!(model.requests().len(), 5);
    }
}

/// `outages.json` has the texts of Hermes about the end of a limit.
#[tokio::test]
async fn a_client_gets_the_end_of_a_limit_in_seconds_since_1970() {
    const END: f64 = 4_102_444_800.0;
    // Hermes looks at what stands beside the error only up to 64 KiB.
    let long = "x".repeat(64 * 1024);
    let limited = StatusCode::TOO_MANY_REQUESTS;
    let inside = json!({"error": {"message": "No", "more": long, "resets_at": END}});
    let beside = json!({"error": {"message": "No", "more": long}, "resets_at": END});
    let short = json!({"error": {"message": "No"}, "resets_at": END});
    let turns = [
        (limited, inside, "rate_limit", json!(END)),
        (limited, beside, "rate_limit", Value::Null),
        (limited, short.clone(), "rate_limit", json!(END)),
        (StatusCode::UNAUTHORIZED, short, "auth", Value::Null),
    ];
    let turns = turns.map(async |(status, error, reason, end)| {
        let reply = || Reply::Raw(status, error.to_string(), End::Closed);
        let model = Model::start([reply(), reply(), reply()]).await;
        let gateway = Gateway::start(&model).await;
        let mut client = gateway.connect().await;
        let chat = client.new_chat().await;
        let result = client.ask(&chat, "Hello?").await["result"].take();
        assert_eq!(result["failure_reason"], reason);
        assert_eq!(result["failure_resets_at"], end);
    });
    futures_util::future::join_all(turns).await;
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
        let messages = requests[1]["messages"].as_array().unwrap();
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

const NOT_PROCESSED: &str =
    "Your request was not processed. Send it again if you still want me to carry it out.";

/// The question as Hermes keeps it. Hermes takes the texts that ask to go on out of the chat when a turn ends, but not
/// those that stand in the question, because no text came before them.
fn question_after(question: &str, parts: &[&str]) -> String {
    const GO_ON: &str = "[System: Your previous response was truncated by the output length limit. \
    Continue exactly where you left off. Do not restart or repeat prior text. Finish the answer directly.]";
    let empty = parts.iter().take_while(|part| part.is_empty()).count();
    // The fourth cut ends the turn.
    [question]
        .into_iter()
        .chain([GO_ON; 3].into_iter().take(empty))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Hermes `test_new_user_message_issues_fresh_request`, `test_ceiling_replaces_scaffolding_with_settled_turn`,
/// and `test_new_turn_does_not_inherit_continuation_counter` in `test_continuation_ceiling_wedge.py`.
/// Also checks `test_continuation_requests_carry_no_marks` and `boosted_output_cap`.
#[tokio::test]
async fn a_turn_after_the_continuation_ceiling_has_the_history_of_hermes_and_a_fresh_budget() {
    const PARTS: [&str; 4] = ["part one ", "part two ", "part three ", "part four."];
    const WHOLE: &str = "part one part two part three part four.";
    const NORMAL: [Option<u32>; 4] = [None, Some(8192), Some(32768), Some(65536)];
    const FIRST_RETRY: [Option<u32>; 5] = [None, Some(8192), None, Some(16384), Some(32768)];
    const SECOND_RETRY: [Option<u32>; 5] = [None, Some(8192), Some(32768), None, Some(32768)];
    for (parts, whole, retry, caps) in [
        (PARTS, Some(WHOLE), None, &NORMAL[..]),
        (
            ["", "part two ", "part three ", "part four."],
            Some("part two part three part four."),
            None,
            &NORMAL[..],
        ),
        (["", "", "", ""], None, None, &NORMAL[..]),
        (PARTS, Some(WHOLE), Some((1, false)), &FIRST_RETRY[..]),
        (PARTS, Some(WHOLE), Some((1, true)), &FIRST_RETRY[..]),
        (PARTS, Some(WHOLE), Some((2, false)), &SECOND_RETRY[..]),
        (PARTS, Some(WHOLE), Some((2, true)), &SECOND_RETRY[..]),
    ] {
        for cut_again in [false, true] {
            recover_after_continuation_ceiling(parts, whole, cut_again, retry, caps).await;
        }
    }
}

async fn recover_after_continuation_ceiling(
    parts: [&'static str; 4],
    whole: Option<&str>,
    cut_again: bool,
    retry: Option<(usize, bool)>,
    caps: &[Option<u32>],
) {
    let (question, response, calls, next) = if cut_again {
        (
            "try again",
            "second turn partial and the rest.",
            2,
            vec![
                Reply::Truncated("second turn partial "),
                Reply::Text(&["and the rest."]),
            ],
        )
    } else {
        ("hi", "Hello!", 1, vec![Reply::Text(&["Hello!"])])
    };
    let mut replies = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        if let Some((before, empty)) = retry
            && index == before
        {
            replies.push(if empty {
                Reply::Text(&[""])
            } else {
                Reply::Refused(StatusCode::TOO_MANY_REQUESTS, "slow down")
            });
        }
        replies.push(Reply::Truncated(part));
    }
    let model = Model::start(replies.into_iter().chain(next)).await;
    let gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let receipt = client.ask(&chat, "write me a long report").await;
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["result"]["partial"], true);
    assert_eq!(receipt["result"]["failure_reason"], "truncated");
    assert_eq!(
        receipt["result"]["api_calls"],
        4 + usize::from(retry.is_some_and(|(_, empty)| empty))
    );
    if let Some(whole) = whole {
        assert_eq!(receipt["result"]["final_response"], whole);
    } else {
        assert!(
            receipt["result"]["final_response"]
                .as_str()
                .unwrap()
                .contains("No visible answer was produced")
        );
    }
    let requests = model.requests();
    assert_eq!(requests.len(), caps.len());
    assert_eq!(
        requests
            .iter()
            .map(|request| request["max_tokens"].clone())
            .collect::<Vec<_>>(),
        caps.iter().map(|cap| json!(cap)).collect::<Vec<_>>()
    );
    for request in &requests {
        for message in request["messages"].as_array().unwrap() {
            assert_eq!(message.as_object().unwrap().len(), 2);
            assert!(message["role"].is_string() && message["content"].is_string());
        }
    }
    let asked = question_after("write me a long report", &parts);
    let mut history = vec![
        json!({"role": "user", "content": asked}),
        json!({"role": "assistant", "content": whole.unwrap_or(NOT_PROCESSED)}),
    ];
    let shown = client.resume(&chat).await;
    assert_eq!(texts(&shown["messages"]), json!(history));

    let receipt = client.ask(&chat, question).await;
    assert_eq!(receipt["outcome"], "completed");
    assert_eq!(receipt["result"]["final_response"], response);
    assert_eq!(receipt["result"]["api_calls"], calls);
    history.push(json!({"role": "user", "content": question}));
    let requests = model.requests();
    assert_eq!(requests.len(), caps.len() + calls);
    assert_eq!(requests[caps.len()]["messages"], json!(history));
    assert_eq!(requests[caps.len()]["max_tokens"], Value::Null);
    if cut_again {
        assert_eq!(requests[caps.len() + 1]["max_tokens"], 8192);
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
    let asked = question_after("write me a long report", &[""]);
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
        requests[2]["messages"],
        json!([
            {"role": "user", "content": asked},
            {"role": "assistant", "content": "Partial report."},
            {"role": "user", "content": "hi"},
        ])
    );
}

/// Hermes `test_terminal_error_keeps_partial_and_collapses_this_turns_trail`,
/// `settle_delivered_partial`, and `_close_durable_failed_turn` define the retained history.
#[tokio::test]
async fn a_failed_continuation_leaves_settled_history_for_the_next_question() {
    const CASES: &[(&[&str], Option<&str>)] = &[
        (&[], None),
        (&[""], None),
        (&["First half."], Some("First half.")),
        (&["", "First half."], Some("First half.")),
        (&["First half ", "second."], Some("First half second.")),
    ];
    for (status, reason) in [
        (StatusCode::UNAUTHORIZED, "auth"),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limit"),
    ] {
        for &(parts, partial) in CASES {
            let replies = parts.iter().copied().map(Reply::Truncated).chain([
                Reply::Refused(status, "cannot answer"),
                Reply::Text(&["Next answer."]),
            ]);
            let model = Model::start(replies).await;
            let gateway =
                Gateway::start_with(&model, "home", "agent: {api_max_retries: 1}\n", &[]).await;
            let mut client = gateway.connect().await;
            let chat = client.new_chat().await;
            let receipt = client.ask(&chat, "write me a report").await;
            assert_eq!(receipt["outcome"], "failed");
            assert_eq!(receipt["result"]["failure_reason"], reason);
            assert_eq!(receipt["result"]["partial"], partial.is_some());
            assert_eq!(receipt["result"]["api_calls"], parts.len() + 1);
            let settled = partial.unwrap_or(NOT_PROCESSED);
            if let Some(partial) = partial {
                assert!(
                    receipt["result"]["final_response"]
                        .as_str()
                        .unwrap()
                        .starts_with(partial)
                );
            }
            let asked = question_after("write me a report", parts);
            let history = json!([
                {"role": "user", "content": asked},
                {"role": "assistant", "content": settled},
            ]);
            let shown = client.resume(&chat).await;
            assert_eq!(texts(&shown["messages"]), history);
            assert_eq!(model.requests().len(), parts.len() + 1);

            let receipt = client.ask(&chat, "hello").await;
            assert_eq!(receipt["outcome"], "completed");
            assert_eq!(receipt["result"]["final_response"], "Next answer.");
            assert_eq!(receipt["result"]["api_calls"], 1);
            let requests = model.requests();
            assert_eq!(requests.len(), parts.len() + 2);
            let request = requests.last().unwrap();
            assert_eq!(request["max_tokens"], Value::Null);
            assert_eq!(
                request["messages"],
                json!([
                    {"role": "user", "content": asked},
                    {"role": "assistant", "content": settled},
                    {"role": "user", "content": "hello"},
                ])
            );
        }
    }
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
    let tools = json!({"request_id": "b", "source": "cli", "toolsets": "web"});
    let refused = client.call("session.create", tools).await;
    assert_eq!(refused["error"]["code"], 4001);
    assert_eq!(refused["error"]["message"], "invalid_params");
    assert_eq!(refused["error"]["data"]["fields"], json!(["toolsets"]));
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
        json!(["active-work", "identify", "rescan-profiles", "status"])
    );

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
    let reason = "auto-started gateway idle for 0s (gateway.unmanaged_idle_exit_seconds)";
    assert_eq!(gateway.state()["exit_reason"], reason);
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
