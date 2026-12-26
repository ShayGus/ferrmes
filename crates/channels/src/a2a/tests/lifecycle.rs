//! A stopped agent, multiple waiters, and damaged binary transcripts cannot
//! all be represented by a sequence of successful HTTP requests. Replay the
//! pinned adapter and task-store probes from `a2a_oracle.py lifecycle` here.
use super::*;
use crate::{MessageKind, RawMessage, SessionSource};
use protocol::Identity;
use store::{Query, Scope};

fn reference() -> Value {
    read_json("a2a_lifecycle.json")
}

fn id(task: impl Into<String>, context: &str) -> Identity {
    Identity {
        task: task.into(),
        context: context.to_owned(),
    }
}

fn pair(outcome: &Outcome) -> Value {
    json!([outcome.state.name(), outcome.reply])
}

#[tokio::test]
async fn retry_reads_the_whole_conversation_before_marking_an_input_seen() {
    let home = tempfile::tempdir().unwrap();
    let history = &reference()["history"];
    let logs = home.path().join("a2a_conversations");
    fs::create_dir(&logs).unwrap();
    for (name, data) in history["files"].as_object().unwrap() {
        fs::write(
            logs.join(name),
            base16ct::lower::decode_vec(data.as_str().unwrap()).unwrap(),
        )
        .unwrap();
    }
    let channel = Runtime::new(&json!({})).open(home.path());
    let names = channel.list_conversations().await.unwrap();
    let names: Vec<_> = names.iter().map(|s| s.to_str().unwrap()).collect();
    assert_eq!(json!(names), history["names"]);
    let files = &channel.core.files;
    for case in history["cases"].as_array().unwrap() {
        let key = case["key"].as_str().unwrap();
        let limit = case["limit"].as_i64().unwrap();
        let rows = channel.load_conversation(key, limit).await.unwrap();
        let recorded: Vec<_> = rows.iter().map(ferrmes_types::Json::as_str).collect();
        assert_eq!(json!(recorded), case["rows"], "{key} limit {limit}");
        assert_eq!(files.logged(key, "sent"), case["seen"], "{key}");
    }
}

#[tokio::test]
async fn claims_survive_restart_and_partial_records() {
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("a2a_conversations");
    fs::create_dir(&logs).unwrap();
    let open = || Arc::new(Conversations::new(home.path().to_owned()));
    let live = open();
    let now = 1_767_225_600.25;
    for case in reference()["owners"].as_array().unwrap() {
        let name = case["context"].as_str().unwrap();
        let path = logs.join(format!("{name}.jsonl"));
        if let Some(start) = case["before"].as_str() {
            fs::write(&path, base16ct::lower::decode_vec(start).unwrap()).unwrap();
        }
        let first = live.admit(name, "one", true, now, Some("key")).await;
        assert_eq!(json!(first.err()), case["first"], "{name}");
        assert_eq!(json!(first.ok()), case["duplicate"], "{name}");
        for (field, files) in [("other", Arc::clone(&live)), ("restarted", open())] {
            let result = files.admit(name, "two", true, now, None).await;
            assert_eq!(json!(result.err()), case[field], "{name} {field}");
        }
        let bytes = fs::read(path).unwrap();
        assert_eq!(
            base16ct::lower::encode_string(&bytes),
            case["after"],
            "{name}"
        );
    }
}

#[tokio::test]
async fn concurrent_claims_have_a_single_durable_owner() {
    let home = tempfile::tempdir().unwrap();
    let files = Arc::new(Conversations::new(home.path().to_owned()));
    let (one, two) = tokio::join!(
        files.admit("same", "one", true, 100.0, None),
        files.admit("same", "two", true, 100.0, None)
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let fresh = Arc::new(Conversations::new(home.path().to_owned()));
    assert_eq!(one, fresh.admit("same", "one", true, 101.0, None).await);
    assert_eq!(two, fresh.admit("same", "two", true, 101.0, None).await);
    let log = fs::read_to_string(home.path().join("a2a_conversations/same.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1);
}

#[test]
fn limits_expire_after_the_exact_boundary() {
    let mut store = Store::default();
    let expected = &reference()["store"];
    for sample in expected["hits"].as_array().unwrap() {
        let now = sample[0].as_f64().unwrap();
        let peer = sample[1].as_str().unwrap();
        assert_eq!(store.allowed(peer, now, 2), sample[2], "{sample}");
        assert_eq!(store.turn(peer, now), sample[3], "{sample}");
    }
    let mut retries = vec![
        store.remember("first"),
        store.remember("second"),
        store.remember("first"),
    ];
    for index in 0..999 {
        assert!(!store.remember(&index.to_string()));
    }
    retries.extend([store.remember("first"), store.remember("second")]);
    store.forget("first");
    retries.push(store.remember("first"));
    assert_eq!(json!(retries), expected["retries"]);
}

#[tokio::test]
async fn subscribers_see_first_completion_and_orphan_failure() {
    let mut store = Store::default();
    let wire = Wire::Recorded(AtomicU64::new(1));
    let cfg = settings(&Value::Null, Path::new("."));
    let scope = Scope::new(&cfg.root, "");
    let expected = &reference()["store"];
    for key in ["active", "stale", "complete", "open"] {
        store.create(&id(key, "chat"), scope.clone(), &wire);
    }
    store.activate("active", false);
    let mut one = store
        .subscribe("complete", &scope)
        .unwrap()
        .receiver
        .unwrap();
    let mut two = store
        .subscribe("complete", &scope)
        .unwrap()
        .receiver
        .unwrap();
    let hidden = store
        .subscribe("complete", &Scope::new(&cfg.root, "two"))
        .is_none();
    assert_eq!(hidden, expected["scoped"]);
    let first = store.complete("complete", Outcome::new(State::Completed, "one"));
    let second = store.complete("complete", Outcome::failed("two"));
    assert_eq!(json!([first, second]), expected["completions"]);
    one.changed().await.unwrap();
    two.changed().await.unwrap();
    let late = store.subscribe("complete", &scope).unwrap();
    assert!(late.receiver.is_none());
    assert_eq!(
        json!([
            pair(&one.borrow()),
            pair(&two.borrow()),
            pair(&late.current)
        ]),
        expected["watched"]
    );
    assert!(store.complete("open", Outcome::new(State::InputRequired, "clarify")));
    let mut open = store.subscribe("open", &scope).unwrap().receiver.unwrap();
    assert_eq!(!open.has_changed().unwrap(), expected["pending"]);
    let now = wire.time();
    assert_eq!(
        json!(store.expire(now + 300.0, 300.0)),
        expected["boundary"]
    );
    assert_eq!(json!(store.expire(now + 300.5, 300.0)), expected["expired"]);
    open.changed().await.unwrap();
    assert_eq!(pair(&open.borrow()), expected["orphan"]);
    store.release("active");
    assert_eq!(
        json!(store.expire(now + 300.5, 300.0)),
        expected["released"]
    );
    for index in 0..503 {
        let key = id(index.to_string(), "chat");
        store.create(&key, scope.clone(), &wire);
        if index != 1 {
            assert!(store.complete(&key.task, Outcome::new(State::Completed, "")));
        }
    }
    let params = json!({"pageSize":7,"pageToken":"495"});
    let page = store.query(Query::List, &Value::Null, &params, &scope, &wire);
    let result = &page["result"];
    let keys: Vec<_> = result["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["id"])
        .collect();
    assert_eq!(json!(keys), expected["page"]);
    assert_eq!(result["totalSize"], expected["count"]);
    assert_eq!(expected["token"], 0);
    assert_eq!(result["nextPageToken"], "");
}

async fn send(channel: &A2aChannel, name: &str, text: &str, notify: Option<bool>) -> String {
    let mut target = Recipient::chat(name);
    target.notify = notify;
    channel
        .send(&target, text)
        .await
        .unwrap()
        .message_id
        .unwrap()
}

#[tokio::test]
async fn only_final_sends_wake_the_oldest_waiter() {
    let home = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(&Value::Null);
    let channel = runtime.open(home.path());
    let core = &channel.core;
    let expected = &reference()["pending"];
    let mut waiting = Vec::new();
    for (index, context) in ["a", "a", "b", "a", "d", "d", "e", "f"]
        .into_iter()
        .enumerate()
    {
        let task = id(index.to_string(), context);
        let mut store = core.store();
        store.create(&task, Scope::new(&core.settings.root, ""), &core.wire);
        waiting.push(store.activate(&task.task, true).unwrap());
    }
    let mut ids = vec![
        send(&channel, "a", "progress", None).await,
        send(&channel, "a", "draft", Some(false)).await,
        send(&channel, "b", "third", Some(true)).await,
        send(&channel, "a", "first", Some(true)).await,
    ];
    let resolved: Vec<_> = waiting.iter_mut().map(|rx| rx.try_recv().ok()).collect();
    let done: Vec<_> = resolved.iter().map(Option::is_some).collect();
    assert_eq!(json!(done), expected["done"]);
    for (index, outcome) in [
        (0, ProcessingOutcome::Failure),
        (3, ProcessingOutcome::Success),
        (4, ProcessingOutcome::Failure),
        (5, ProcessingOutcome::Cancelled),
    ] {
        let mut event = MessageEvent::new(
            SessionSource::new(Platform::A2A, "a"),
            "",
            MessageKind::Text,
            RawMessage::None,
        );
        event.message_id = index.to_string();
        channel
            .on_processing_complete(&event, outcome, Some("streamed"))
            .await;
    }
    ids.push(send(&channel, "a", "second", Some(true)).await);
    ids.push(send(&channel, "other", "missing", Some(true)).await);
    channel.disconnect().await;
    assert_eq!(json!(ids), expected["ids"]);
    for (i, (mut rx, early)) in waiting.into_iter().zip(resolved).enumerate() {
        let reply = early.unwrap_or_else(|| rx.try_recv().unwrap());
        assert_eq!(pair(&reply), expected["replies"][i], "waiter {i}");
    }
}

#[tokio::test]
async fn hermes_claim_survives_eviction_before_first_dispatch() {
    let home = tempfile::tempdir().unwrap();
    let files = Arc::new(Conversations::new(home.path().to_owned()));
    assert_eq!(
        files.admit("held", "alice", true, 100.0, None).await,
        Ok(false)
    );
    for i in 0..10_000 {
        files
            .admit(&format!("other{i}"), "alice", false, 101.0, None)
            .await
            .unwrap();
    }
    assert_eq!(
        files.admit("held", "bob", true, 102.0, None).await,
        Err(
            "This contextId belongs to another client. Omit contextId to start a new conversation."
        )
    );
    files
        .record(
            &id("first", "held"),
            "alice",
            103.0,
            "ok",
            conversation::Direction::Out,
        )
        .await;
    let log = fs::read_to_string(home.path().join("a2a_conversations/held.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 2);
}

#[tokio::test]
async fn hermes_audit_never_recreates_removed_or_renamed_profiles() {
    for rename in [true, false] {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join(".hermes/profiles/b");
        fs::create_dir_all(&home).unwrap();
        let files = Arc::new(Conversations::new(home.clone()));
        if rename {
            fs::rename(&home, home.with_file_name("c")).unwrap();
        } else {
            let deleted = home.with_file_name(".deleted");
            fs::create_dir(&deleted).unwrap();
            fs::write(deleted.join("b"), "{}").unwrap();
            fs::remove_dir(&home).unwrap();
        }
        for direction in [
            conversation::Direction::In {
                input: None,
                retry: false,
            },
            conversation::Direction::Out,
        ] {
            files
                .record(&id("task", "ctx"), "alice", 101.0, "sample", direction)
                .await;
            assert!(!home.exists());
        }
    }
}
