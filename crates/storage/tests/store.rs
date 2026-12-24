//! What the comparison with Hermes in `hermes.rs` cannot show: the file itself, writers at the same time and damage.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};

use ferrmes_storage::{Store, StoreError};
use ferrmes_types::{
    AssistantMessage, BatchMessage, Content, Effect, Message, MessageDetails, MessageId,
    MessageLinks, NewMessage, NewSession, OtherMessage, ProviderJson, Reasoning, Role, SessionId,
    Source, SystemMessage, Timestamp, ToolCall, ToolMessage, UserMessage,
};
use rusqlite::Connection;
use serde_json::json;
use tempfile::TempDir;

fn home() -> (TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    (home, path)
}

fn id(name: &'static str) -> SessionId {
    SessionId::new(name).unwrap()
}

fn session(name: &'static str) -> NewSession {
    NewSession::new(id(name), Source::new("cli").unwrap())
}

fn user(content: impl Into<Content>) -> NewMessage {
    UserMessage::new(content).into()
}

fn rights(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn only_the_owner_can_use_the_files() {
    let (home, path) = home();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&session("s")).unwrap();
    let files = ["state.db", "state.db-wal", "state.db-shm"].map(|name| home.path().join(name));
    for file in &files {
        assert_eq!(rights(file), 0o600, "{}", file.display());
        fs::set_permissions(file, Permissions::from_mode(0o644)).unwrap();
    }
    let _second = Store::open(&path, None).unwrap();
    for file in &files {
        assert_eq!(rights(file), 0o600, "{}", file.display());
    }
}

#[test]
fn the_owner_can_keep_the_file_in_another_place() {
    let (_home, path) = home();
    let (_other_home, real) = home_with_session();
    symlink(&real, &path).unwrap();
    let store = Store::open(&path, None).unwrap();
    assert!(store.session(&id("s")).unwrap().is_some());
}

fn home_with_session() -> (TempDir, PathBuf) {
    let (home, path) = home();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&session("s")).unwrap();
    (home, path)
}

#[test]
fn a_link_beside_the_file_is_refused() {
    let (home, path) = home();
    let target = home.path().join("target");
    fs::write(&target, "mine").unwrap();
    symlink(&target, home.path().join("state.db-wal")).unwrap();
    assert!(matches!(
        Store::open(&path, None),
        Err(StoreError::File { .. })
    ));
    assert_eq!(fs::read(&target).unwrap(), b"mine");
}

#[test]
fn a_file_that_cannot_be_used_stays_as_it_is() {
    let (home, path) = home();
    let missing = home.path().join("missing").join("state.db");
    assert!(matches!(
        Store::open(&missing, None),
        Err(StoreError::File { .. })
    ));

    let text = "This is not a database. ".repeat(100);
    fs::write(&path, &text).unwrap();
    assert!(matches!(
        Store::open(&path, None),
        Err(StoreError::Sqlite(_))
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_file_of_an_older_hermes_is_refused() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    conn.execute("UPDATE schema_version SET version = 34", [])
        .unwrap();
    assert!(matches!(
        Store::open(&path, None),
        Err(StoreError::TooOld(34))
    ));
}

/// Hermes sees by this number that somebody put another file in the place of this one.
#[test]
fn a_new_file_has_the_number_that_hermes_gives() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    let query = "SELECT value FROM state_meta WHERE key = 'db_file_generation'";
    let generation: String = conn.query_one(query, [], |row| row.get(0)).unwrap();
    let number: i64 = conn
        .query_one("PRAGMA application_id", [], |row| row.get(0))
        .unwrap();
    let start = i64::from_str_radix(&generation[..8], 16).unwrap();
    assert_eq!((generation.len(), number), (32, start % 0x8000_0000));
}

#[test]
fn an_existing_file_keeps_its_journal() {
    let (_home, path) = home_with_session();
    let journal = |change: &str| -> String {
        let conn = Connection::open(&path).unwrap();
        conn.query_one(&format!("PRAGMA journal_mode{change}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    assert_eq!(journal(""), "wal");
    assert_eq!(journal("=delete"), "delete");
    let mut store = Store::open(&path, None).unwrap();
    store.append(&id("s"), &user("hello")).unwrap();
    assert_eq!(journal(""), "delete");
}

#[test]
fn many_programs_can_make_the_same_file_at_the_same_time() {
    for _ in 0..10 {
        let (_home, path) = home();
        thread::scope(|scope| {
            for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
                let path = &path;
                scope.spawn(move || {
                    let mut store = Store::open(path, None).unwrap();
                    store.create_session(&session(name)).unwrap();
                });
            }
        });
        let conn = Connection::open(&path).unwrap();
        let count = |table| -> i64 {
            conn.query_one(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
        };
        assert_eq!((count("sessions"), count("schema_version")), (8, 1));
    }
}

#[test]
fn many_writers_lose_nothing() {
    const WRITERS: usize = 8;
    const MESSAGES: usize = 25;
    let (_home, path) = home_with_session();
    let ids: Vec<MessageId> = thread::scope(|scope| {
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let path = &path;
                scope.spawn(move || {
                    let mut store = Store::open(path, None).unwrap();
                    let mut append =
                        |number| store.append(&id("s"), &user(format!("{writer}-{number}")));
                    (0..MESSAGES)
                        .map(|number| append(number).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        writers
            .into_iter()
            .flat_map(|writer| writer.join().unwrap())
            .collect()
    });
    let store = Store::open(&path, None).unwrap();
    let messages = store.messages(&id("s")).unwrap();
    let count = store.session(&id("s")).unwrap().unwrap().message_count;
    assert_eq!(messages.len(), WRITERS * MESSAGES);
    assert_eq!(usize::try_from(count), Ok(WRITERS * MESSAGES));
    assert_eq!(
        messages
            .iter()
            .map(|message| message.id)
            .collect::<BTreeSet<_>>(),
        ids.into_iter().collect()
    );
    let uids: HashSet<_> = messages.iter().map(|message| &message.uid).collect();
    assert_eq!(uids.len(), messages.len());
}

#[test]
fn a_group_is_saved_completely_or_not_at_all() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    store.append(&id("s"), &user("before")).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER full BEFORE INSERT ON messages WHEN new.content = 'third'
         BEGIN SELECT RAISE(ABORT, 'the disk is full'); END",
    )
    .unwrap();
    let group = ["first", "second", "third"].map(|text| BatchMessage::from(user(text)));
    assert!(matches!(
        store.append_batch(&id("s"), &group),
        Err(StoreError::Sqlite(_))
    ));
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(store.session(&id("s")).unwrap().unwrap().message_count, 1);
}

#[test]
fn the_caller_gets_what_the_store_gave_to_each_message() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let group: [BatchMessage; 3] = [
        UserMessage::new("question").into(),
        AssistantMessage {
            tool_calls: vec![ToolCall::from(json!({"id": "call_1"}))],
            ..AssistantMessage::default()
        }
        .into(),
        ToolMessage {
            call_id: Some("call_1".into()),
            ..ToolMessage::new("result")
        }
        .into(),
    ];
    let appended = store.append_batch(&id("s"), &group).unwrap();
    let stored = store.messages(&id("s")).unwrap();
    assert_eq!(appended.len(), stored.len());
    for (appended, stored) in appended.iter().zip(&stored) {
        assert_eq!(appended.id, stored.id);
        assert_eq!(Some(appended.timestamp), stored.timestamp);
        assert_eq!(Some(&appended.uid), stored.uid.as_ref());
        assert_eq!(appended.links, stored.links);
    }
    assert!(stored.is_sorted_by(|one, next| one.timestamp < next.timestamp));
    let answered_call = appended[2].links.answered_call.as_ref();
    assert!(answered_call.is_some());
    let calls = serde_json::to_value(&appended[1].links.tool_calls).unwrap();
    assert_eq!(calls, json!({"call_1": answered_call}));
}

/// Hermes adds the check sum to these messages itself. A wrong one would stay.
#[test]
fn a_message_with_its_own_rule_gets_no_check_sum() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let steer = |api_content| NewMessage {
        details: MessageDetails {
            display_kind: Some("steer".to_owned()),
            api_content,
            ..MessageDetails::default()
        },
        ..user("question")
    };
    let end = "summary --- END OF CONTEXT SUMMARY — respond to the message below ---";
    let start = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";
    let mut has_check_sum = |message: NewMessage| -> bool {
        let row = store.append(&id("s"), &message).unwrap();
        let conn = Connection::open(&path).unwrap();
        conn.query_one(
            "SELECT display_identity IS NOT NULL FROM messages WHERE id = ?",
            [row.get()],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert!(has_check_sum(steer(None)));
    assert!(!has_check_sum(steer(Some("go left".to_owned()))));
    assert!(!has_check_sum(user(end)));
    assert!(!has_check_sum(user(
        json!([{"type": "text", "text": start}])
    )));
    assert!(has_check_sum(AssistantMessage::new(end).into()));
}

#[test]
fn a_damaged_value_hides_nothing_else() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO messages (session_id, role, content, timestamp, token_count, finish_reason, tool_name)
         VALUES ('s', 'assistant', 'text', 'not a time', 'many', x'ff', CAST(x'ff' AS TEXT)),
                ('s', 'assistant', x'ff', 1.0, 1, 'stop', NULL),
                ('s', x'ff', 'no role', 1798040474654.0, -1, NULL, NULL);
         UPDATE messages SET tool_calls = '{', tool_call_uids = '[1]', absorbed_message_uids = '{' WHERE content = 'text';
         UPDATE sessions SET message_count = 'many', title = x'ff', cwd = x'ff', model = 'm', source = x'ff' WHERE id = 's';",
    )
    .unwrap();
    let store = Store::open(&path, None).unwrap();
    let [text, no_text, no_role] = store.messages(&id("s")).unwrap().try_into().unwrap();
    assert_eq!(text.body, AssistantMessage::new("text").into());
    assert_eq!(
        (text.timestamp, text.links),
        (None, MessageLinks::default())
    );
    let expected = AssistantMessage {
        token_count: Some(1),
        finish_reason: Some("stop".to_owned()),
        ..AssistantMessage::default()
    };
    assert_eq!(no_text.body, expected.into());
    assert_eq!(no_text.timestamp, Timestamp::try_from(1.0).ok());
    let expected = OtherMessage::new(Role::from(""), "no role");
    assert_eq!(no_role.body, expected.into());
    assert_eq!(no_role.timestamp, None);
    let session = store.session(&id("s")).unwrap().unwrap();
    assert_eq!((session.message_count, session.details.cwd), (0, None));
    assert_eq!(session.details.model.as_deref(), Some("m"));
    assert_eq!(session.source, Source::unknown());
}

#[test]
fn a_damaged_checkpoint_does_not_stop_a_write() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO messages (session_id, role, timestamp, codex_reasoning_items)
         VALUES ('s', 'assistant', 1.0, CAST(x'ff' AS TEXT) || '\"compaction\"')",
        [],
    )
    .unwrap();
    let checkpoint = json!([{"type": "compaction", "encrypted_content": "new"}]);
    let answer = AssistantMessage {
        reasoning: Reasoning {
            codex_reasoning_items: Some(ProviderJson::Value(checkpoint)),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    store.append_batch(&id("s"), &[answer.into()]).unwrap();
    assert_eq!(store.messages(&id("s")).unwrap().len(), 2);
}

/// A cell can have the text of a chat in it, and the log is not the place for that.
#[test]
fn the_log_names_a_damaged_column_but_not_its_value() {
    let (home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO messages (session_id, role, content, timestamp, token_count, tool_calls, tool_call_uids)
         VALUES ('s', 'user', 'text', 1.0, 'private', '\"private\"', '{\"private\": 1}')",
    )
    .unwrap();
    let store = Store::open(&path, None).unwrap();
    let log = log_of(&home, || {
        store.messages(&id("s")).unwrap();
    });
    for column in ["token_count", "tool_calls", "tool_call_uids"] {
        assert!(log.contains(column), "{column} is missing in: {log}");
    }
    assert!(!log.contains("private"), "{log}");
}

/// Runs the work and returns what it wrote to the log.
fn log_of(home: &TempDir, work: impl FnOnce()) -> String {
    let path = home.path().join("log");
    let subscriber = tracing_subscriber::fmt()
        .with_writer(Mutex::new(File::create(&path).unwrap()))
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, work);
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_damaged_time_is_in_the_log_and_a_missing_one_is_not() {
    let (home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&session("damaged")).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE sessions SET ended_at = 8.4e252 WHERE id = 'damaged'",
        [],
    )
    .unwrap();
    let log = log_of(&home, || {
        for name in ["s", "damaged"] {
            assert_eq!(store.session(&id(name)).unwrap().unwrap().ended_at, None);
        }
    });
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(
        log.contains("WARN") && log.contains("damaged") && log.contains("ended_at"),
        "{log}"
    );
}

#[test]
fn a_lone_surrogate_from_hermes_is_readable() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO messages (session_id, role, content, timestamp, tool_calls)
         VALUES ('s', 'assistant', ?, 1.0, ?)",
        ("\0json:[\"\\ud800 price\"]", r#"[{"id": "\udc00"}]"#),
    )
    .unwrap();
    let store = Store::open(&path, None).unwrap();
    let expected = AssistantMessage {
        tool_calls: vec![json!({"id": "\u{fffd}"}).into()],
        ..AssistantMessage::new(json!(["\u{fffd} price"]))
    };
    assert_eq!(store.messages(&id("s")).unwrap()[0].body, expected.into());
}

#[test]
fn the_same_chat_in_two_homes_is_two_chats() {
    let (_home, path) = home();
    let (_other_home, other_path) = home();
    let mut store = Store::open(&path, Some("default")).unwrap();
    let mut other = Store::open(&other_path, Some("writer")).unwrap();
    for (store, text) in [(&mut store, "one"), (&mut other, "two")] {
        store.create_session(&session("s")).unwrap();
        store.append(&id("s"), &user(text)).unwrap();
    }
    for (store, profile, text) in [(&store, "default", "one"), (&other, "writer", "two")] {
        let session = store.session(&id("s")).unwrap().unwrap();
        let messages = store.messages(&id("s")).unwrap();
        assert_eq!(session.details.profile_name.as_deref(), Some(profile));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].body, UserMessage::new(text).into());
    }
}

#[test]
fn a_message_needs_a_role() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let message = OtherMessage::new(Role::from(""), "text").into();
    assert!(matches!(
        store.append(&id("s"), &message),
        Err(StoreError::NoRole)
    ));
    assert_eq!(store.messages(&id("s")).unwrap(), Vec::new());
}

#[test]
fn each_role_comes_back_with_its_own_type() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let messages: [Message; 5] = [
        SystemMessage::new("rules").into(),
        UserMessage::new("question").into(),
        AssistantMessage {
            finish_reason: Some("stop".to_owned()),
            token_count: Some(3),
            ..AssistantMessage::new("answer")
        }
        .into(),
        ToolMessage {
            call_id: Some("call_1".into()),
            tool_name: Some("terminal".to_owned()),
            effect: Some(Effect::Unknown),
            ..ToolMessage::new("result")
        }
        .into(),
        OtherMessage::new(Role::from("session_meta"), "data").into(),
    ];
    for message in &messages {
        store.append(&id("s"), &message.clone().into()).unwrap();
    }
    let stored = store.messages(&id("s")).unwrap();
    assert!(stored.iter().map(|stored| &stored.body).eq(&messages));
}
