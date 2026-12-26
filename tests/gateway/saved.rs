//! Saved chats in cases that the answers of Hermes in `chats.rs` do not have.

use std::time::Duration;

use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Value, json};

use crate::kit::{Client, Gateway, Model, Reply, command, output_of, soon};

/// The time for one answer of the gateway when it waits for nothing. Another program holds the file for longer.
const AT_ONCE: Duration = Duration::from_secs(5);

/// Hermes: `gateway/test_session_store_lock_off_io.py` and `hermes_cli/test_transcript_read_pool.py`.
#[tokio::test]
async fn a_chat_that_waits_for_the_file_does_not_stop_the_others() {
    let model = Model::start([
        Reply::Text(&["One."]),
        Reply::Held(vec!["Two".to_owned(), ".".to_owned()]),
        Reply::Text(&["Three."]),
    ])
    .await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let closed = client.new_chat_of("closed", "cli").await;
    client.ask(&closed, "One?").await;
    gateway.start_again().await;
    let (mut client, mut other) = (gateway.connect().await, gateway.connect().await);
    let running = client.new_chat_of("running", "cli").await;
    let waiting = other.new_chat_of("waiting", "cli").await;
    let question = json!({"session_id": running, "input_id": "a", "text": "Two?"});
    client.call("prompt.submit", question).await;
    client.event_of_type("message.delta").await;

    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    file.execute_batch("BEGIN IMMEDIATE").unwrap();
    let question = json!({"session_id": waiting, "input_id": "b", "text": "Three?"});
    let waits = tokio::spawn(async move { other.call("prompt.submit", question).await });
    tokio::time::sleep(Duration::from_millis(200)).await;

    // The other chats answer: the one with the running turn, and one that the gateway reads from the file.
    let others = async {
        let now = client.resume(&running).await;
        assert_eq!(now["running"], true);
        let saved = client.resume(&closed).await;
        assert_eq!(texts(&saved["messages"]), ["One?", "One."]);
    };
    tokio::time::timeout(AT_ONCE, others).await.unwrap();
    assert!(!waits.is_finished());

    file.execute_batch("ROLLBACK").unwrap();
    let accepted = soon(waits).await.unwrap();
    assert_eq!(accepted["result"]["status"], "queued", "{accepted}");
    model.go_on();
    client.event_of_type("message.complete").await;
}

fn texts(messages: &Value) -> Vec<&str> {
    let messages = messages.as_array().unwrap().iter();
    messages
        .map(|message| message["content"].as_str().unwrap())
        .collect()
}

/// The texts, the code and the state are those of Hermes when `state.db` is a folder.
#[tokio::test]
async fn the_gateway_does_not_start_without_its_file() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    std::fs::create_dir_all(home.join("state.db")).unwrap();
    let (code, output) = output_of(command(&home)).await;
    assert_eq!(code, Some(1));
    let warning = "[gateway] Warning: SQLite session store unavailable, falling back to JSONL: unable to open \
                   database file";
    assert!(output.lines().any(|line| line == warning), "{output}");
    let state = std::fs::read(home.join("gateway_state.json")).unwrap();
    let state: Value = serde_json::from_slice(&state).unwrap();
    let state = ["gateway_state", "exit_reason", "session_store"].map(|name| &state[name]);
    let expected = [
        json!("starting"),
        Value::Null,
        json!({"status": "unavailable"}),
    ];
    assert_eq!(state, expected.each_ref());
}

/// Hermes can also ask the model then, because it saves the settings of each chat (ferrmes-9ac.4).
#[tokio::test]
async fn a_saved_chat_opens_with_a_mistake_in_the_settings() {
    let model = Model::start([Reply::Text(&["One."])]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    client.ask(&chat, "One?").await;
    std::fs::write(gateway.home().join("config.yaml"), "model: [").unwrap();
    gateway.start_again().await;
    let mut client: Client = gateway.connect().await;
    let now = client.resume(&chat).await;
    assert_eq!(texts(&now["messages"]), ["One?", "One."]);
    assert_eq!(now["info"]["model"], "small");
    let receipt = client.ask(&chat, "Two?").await;
    assert_eq!(receipt["outcome"], "failed");
    let answer = receipt["result"]["final_response"].as_str().unwrap();
    assert!(
        answer.starts_with("This chat cannot ask a model: "),
        "{answer}"
    );
}

/// Hermes takes over such a chat and saves its settings with the new route. With the route alone Hermes would not open
/// the chat any more, so ferrmes does not touch it (ferrmes-9ac.4).
#[tokio::test]
async fn a_chat_from_before_the_gateway_stays_as_it_is() {
    let model = Model::start([]).await;
    let gateway = Gateway::start(&model).await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let old = "INSERT INTO sessions(id, source, started_at) VALUES ('old1', 'cli', 1798000000)";
    file.execute_batch(old).unwrap();
    let mut client = gateway.connect().await;
    for method in ["session.resume", "session.stats"] {
        let answer = client.call(method, json!({"session_id": "old1"})).await;
        assert_eq!(answer["error"]["message"], "not_found", "{answer}");
    }
    let has_route = "SELECT CONCAT(session_key, chat_id, user_id, origin_json) != '' FROM sessions";
    let has_route: bool = file.query_row(has_route, [], |row| row.get(0)).unwrap();
    assert!(!has_route);
}

/// The lines are those of Hermes for the same steps.
#[tokio::test]
async fn a_problem_with_the_file_is_in_the_log() {
    let model = Model::start([Reply::Text(&["One."]), Reply::Text(&["Two."])]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let refuse =
        "CREATE TRIGGER bad BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT, 'no room'); END";
    file.execute_batch(refuse).unwrap();
    client.ask(&chat, "One?").await;
    let damage = "DROP TRIGGER bad; ALTER TABLE messages RENAME TO messages_away";
    file.execute_batch(damage).unwrap();
    client.resume(&chat).await;
    client
        .call("session.resume", json!({"session_id": "short"}))
        .await;

    // The last lines are in the file when the gateway ends.
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let log = std::fs::read_to_string(gateway.home().join("logs/agent.log")).unwrap();
    let start = &chat[..47];
    for line in [
        format!("WARNING [{chat}] run_agent: Session DB append_message failed: no room"),
        format!(
            "WARNING gateway.session_controls: session.resume storage failure for profile=default \
             session_id='{start}… (72 chars): no such table: messages"
        ),
    ] {
        assert!(log.contains(&line), "{line}\n{log}");
    }
}

/// Hermes: `database` in `config.yaml`.
#[tokio::test]
async fn the_file_opens_with_the_settings_of_the_person() {
    let model = Model::start([]).await;
    let settings = "database: {journal_mode: delete}\n";
    let gateway = Gateway::start_with(&model, "home", settings, &[]).await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let mode: String = file
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "delete");
}

/// As in Hermes, the first reason for the end of a turn counts. The question comes slowly into the file here, so both
/// reasons are there before the turn ends.
#[tokio::test]
async fn a_person_who_stops_a_turn_gets_no_notice_of_the_gateway() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let mut client = gateway.connect().await;
    let chat = client.new_chat().await;
    let file = Connection::open(gateway.home().join("state.db")).unwrap();
    let slow = "CREATE TRIGGER slow BEFORE INSERT ON messages WHEN new.role = 'user' BEGIN
             SELECT count(*) FROM (WITH RECURSIVE number(n) AS
                 (SELECT 1 UNION ALL SELECT n + 1 FROM number WHERE n < 5000000) SELECT n FROM number);
         END";
    file.execute_batch(slow).unwrap();
    let request = json!({"session_id": chat, "input_id": "1", "text": "One?"});
    client.call("prompt.submit", request).await;
    let turn = loop {
        let now = client.resume(&chat).await;
        if now["running"] == true {
            break now["execution_generation"].clone();
        }
    };
    let request = json!({"session_id": chat, "execution_generation": turn});
    client.call("session.interrupt", request).await;
    gateway.send_signal(Signal::TERM);
    let end = client.event_of_type("message.complete").await;
    assert_eq!(end["outcome"], "cancelled");
    assert!(end.get("warning").is_none(), "{end}");
    gateway.wait().await;
    let last = "SELECT content FROM messages ORDER BY id DESC LIMIT 1";
    let last: String = file.query_row(last, [], |row| row.get(0)).unwrap();
    assert!(
        last.starts_with("Your request was not processed."),
        "{last}"
    );
}
