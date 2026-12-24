//! What the comparison with Hermes in `hermes.rs` cannot show: the file itself, writers at the same time and damage.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::BTreeSet,
    fs::{self, File, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};

use ferrmes_storage::{
    EmptyName, NewMessage, NewSession, Role, RowId, SessionId, Source, Store, StoreError,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

fn home() -> (TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    (home, path)
}

fn id(name: &'static str) -> SessionId {
    SessionId::new(name).unwrap()
}

fn chat(name: &'static str) -> NewSession {
    NewSession::new(id(name), Source::new("cli").unwrap())
}

fn user(content: impl Into<Value>) -> NewMessage {
    NewMessage::new(Role::USER, content)
}

fn rights(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn only_the_owner_can_use_the_files() {
    let (home, path) = home();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&chat("s")).unwrap();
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
    let (_other_home, real) = home_with_chat();
    symlink(&real, &path).unwrap();
    let store = Store::open(&path, None).unwrap();
    assert!(store.session(&id("s")).unwrap().is_some());
}

fn home_with_chat() -> (TempDir, PathBuf) {
    let (home, path) = home();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&chat("s")).unwrap();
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
    let (_home, path) = home_with_chat();
    let base = Connection::open(&path).unwrap();
    base.execute("UPDATE schema_version SET version = 34", [])
        .unwrap();
    assert!(matches!(
        Store::open(&path, None),
        Err(StoreError::TooOld(34))
    ));
}

/// Hermes sees by this number that somebody put another file in the place of this one.
#[test]
fn a_new_file_has_the_number_that_hermes_gives() {
    let (_home, path) = home_with_chat();
    let base = Connection::open(&path).unwrap();
    let query = "SELECT value FROM state_meta WHERE key = 'db_file_generation'";
    let generation: String = base.query_one(query, [], |row| row.get(0)).unwrap();
    let number: i64 = base
        .query_one("PRAGMA application_id", [], |row| row.get(0))
        .unwrap();
    let start = i64::from_str_radix(&generation[..8], 16).unwrap();
    assert_eq!((generation.len(), number), (32, start % 0x8000_0000));
}

#[test]
fn an_existing_file_keeps_its_journal() {
    let (_home, path) = home_with_chat();
    let journal = |change: &str| -> String {
        let base = Connection::open(&path).unwrap();
        base.query_one(&format!("PRAGMA journal_mode{change}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    assert_eq!(journal(""), "wal");
    assert_eq!(journal("=delete"), "delete");
    let mut store = Store::open(&path, None).unwrap();
    store.append(&id("s"), user("hello")).unwrap();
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
                    store.create_session(&chat(name)).unwrap();
                });
            }
        });
        let base = Connection::open(&path).unwrap();
        let count = |table| -> i64 {
            base.query_one(&format!("SELECT count(*) FROM {table}"), [], |row| {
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
    let (_home, path) = home_with_chat();
    let rows: Vec<RowId> = thread::scope(|scope| {
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let path = &path;
                scope.spawn(move || {
                    let mut store = Store::open(path, None).unwrap();
                    let mut append =
                        |place| store.append(&id("s"), user(format!("{writer}-{place}")));
                    (0..MESSAGES)
                        .map(|place| append(place).unwrap())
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
        rows.into_iter().collect()
    );
    let uids: BTreeSet<_> = messages
        .iter()
        .map(|message| &message.message_uid)
        .collect();
    assert_eq!(uids.len(), messages.len());
}

#[test]
fn a_group_is_saved_completely_or_not_at_all() {
    let (_home, path) = home_with_chat();
    let mut store = Store::open(&path, None).unwrap();
    store.append(&id("s"), user("before")).unwrap();
    let base = Connection::open(&path).unwrap();
    base.execute_batch(
        "CREATE TRIGGER full BEFORE INSERT ON messages WHEN new.content = 'third'
         BEGIN SELECT RAISE(ABORT, 'the disk is full'); END",
    )
    .unwrap();
    let group = ["first", "second", "third"].map(user);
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
    let (_home, path) = home_with_chat();
    let mut store = Store::open(&path, None).unwrap();
    let group = [
        user("question"),
        NewMessage {
            tool_calls: vec![json!({"id": "call_1"})],
            ..NewMessage::new(Role::ASSISTANT, "")
        },
        NewMessage {
            tool_call_id: Some("call_1".to_owned()),
            ..NewMessage::new(Role::TOOL, "result")
        },
    ];
    let given = store.append_batch(&id("s"), &group).unwrap();
    let stored = store.messages(&id("s")).unwrap();
    assert_eq!(given.len(), stored.len());
    for (given, stored) in given.iter().zip(&stored) {
        assert_eq!((given.id, given.timestamp), (stored.id, stored.timestamp));
        assert_eq!(Some(&given.message_uid), stored.message_uid.as_ref());
        assert_eq!(given.tool_call_uid, stored.tool_call_uid);
    }
    assert!(stored.is_sorted_by(|one, next| one.timestamp < next.timestamp));
    let calls = serde_json::to_value(&given[1].tool_call_uids).unwrap();
    assert_eq!(calls, json!({"call_1": given[2].tool_call_uid}));
}

/// Hermes adds the check sum to these messages itself. A wrong one would stay.
#[test]
fn a_message_with_its_own_rule_gets_no_check_sum() {
    let (_home, path) = home_with_chat();
    let mut store = Store::open(&path, None).unwrap();
    let steer = NewMessage {
        display_kind: Some("steer".to_owned()),
        ..user("question")
    };
    let end = "summary --- END OF CONTEXT SUMMARY — respond to the message below ---";
    let start = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";
    let mut has_check_sum = |message: NewMessage| -> bool {
        let row = store.append(&id("s"), message).unwrap();
        let base = Connection::open(&path).unwrap();
        base.query_one(
            "SELECT display_identity IS NOT NULL FROM messages WHERE id = ?",
            [row.get()],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert!(has_check_sum(steer.clone()));
    assert!(!has_check_sum(NewMessage {
        api_content: Some("go left".to_owned()),
        ..steer
    }));
    assert!(!has_check_sum(user(end)));
    assert!(!has_check_sum(user(
        json!([{"type": "text", "text": start}])
    )));
    assert!(has_check_sum(NewMessage::new(Role::ASSISTANT, end)));
}

#[test]
fn a_damaged_value_hides_nothing_else() {
    let (_home, path) = home_with_chat();
    let base = Connection::open(&path).unwrap();
    base.execute_batch(
        "INSERT INTO messages (session_id, role, content, timestamp, token_count, finish_reason, tool_name)
         VALUES ('s', 'user', 'text', 'not a time', 'many', x'ff', CAST(x'ff' AS TEXT)),
                ('s', 'user', x'ff', 1.0, 1, 'stop', 't');
         UPDATE sessions SET message_count = 'many', title = x'ff', cwd = x'ff', model = 'm' WHERE id = 's';",
    )
    .unwrap();
    let store = Store::open(&path, None).unwrap();
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(
        (&messages[0].content, messages[0].token_count),
        (&json!("text"), None)
    );
    assert_eq!(
        (&messages[1].content, messages[1].token_count),
        (&Value::Null, Some(1))
    );
    let chat = store.session(&id("s")).unwrap().unwrap();
    assert_eq!(
        (chat.message_count, chat.cwd, chat.model.as_deref()),
        (0, None, Some("m"))
    );
}

#[test]
fn a_damaged_time_is_in_the_log_and_a_missing_one_is_not() {
    let (home, path) = home_with_chat();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&chat("damaged")).unwrap();
    let base = Connection::open(&path).unwrap();
    base.execute(
        "UPDATE sessions SET ended_at = 8.4e252 WHERE id = 'damaged'",
        [],
    )
    .unwrap();
    let log = home.path().join("log");
    let writer = Mutex::new(File::create(&log).unwrap());
    let subscriber = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        for name in ["s", "damaged"] {
            assert_eq!(store.session(&id(name)).unwrap().unwrap().ended_at, None);
        }
    });
    let log = fs::read_to_string(log).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(
        log.contains("WARN") && log.contains("damaged") && log.contains("ended_at"),
        "{log}"
    );
}

#[test]
fn half_of_a_letter_pair_from_hermes_is_readable() {
    let (_home, path) = home_with_chat();
    let base = Connection::open(&path).unwrap();
    base.execute(
        "INSERT INTO messages (session_id, role, content, timestamp, tool_calls)
         VALUES ('s', 'assistant', ?, 1.0, ?)",
        ("\0json:[\"\\ud800 price\"]", r#"[{"id": "\udc00"}]"#),
    )
    .unwrap();
    let store = Store::open(&path, None).unwrap();
    let message = &store.messages(&id("s")).unwrap()[0];
    assert_eq!(message.content, json!(["\u{fffd} price"]));
    assert_eq!(message.tool_calls, [json!({"id": "\u{fffd}"})]);
}

#[test]
fn the_same_chat_in_two_homes_is_two_chats() {
    let (_home, path) = home();
    let (_other_home, other_path) = home();
    let mut store = Store::open(&path, Some("default")).unwrap();
    let mut other = Store::open(&other_path, Some("writer")).unwrap();
    for (store, text) in [(&mut store, "one"), (&mut other, "two")] {
        store.create_session(&chat("s")).unwrap();
        store.append(&id("s"), user(text)).unwrap();
    }
    for (store, profile, text) in [(&store, "default", "one"), (&other, "writer", "two")] {
        let chat = store.session(&id("s")).unwrap().unwrap();
        let messages = store.messages(&id("s")).unwrap();
        assert_eq!(chat.profile_name.as_deref(), Some(profile));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, text);
    }
}

#[test]
fn a_name_cannot_be_empty() {
    assert_eq!(SessionId::new(""), Err(EmptyName));
    assert_eq!(Role::new(""), Err(EmptyName));
    assert_eq!(Source::new(""), Err(EmptyName));
}
