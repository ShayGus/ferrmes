//! What the comparison with Hermes in `hermes.rs` cannot show: the file itself, writers at the same time and damage.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File, Permissions},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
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

#[test]
fn a_link_to_another_users_file_is_refused() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let (_home, path) = home();
    let target = Path::new("/etc/passwd");
    let before = fs::metadata(target).unwrap();
    assert_eq!(before.uid(), 0);
    let bytes = fs::read(target).unwrap();
    symlink(target, &path).unwrap();
    let error = Store::open(&path, None).unwrap_err();
    assert!(matches!(&error, StoreError::File { path: failed, source }
        if failed == &path && source.to_string() == "it is a link that this user did not make"));
    assert_eq!(
        fs::metadata(target).unwrap().permissions().mode(),
        before.permissions().mode()
    );
    assert_eq!(fs::read(target).unwrap(), bytes);
}

fn home_with_session() -> (TempDir, PathBuf) {
    let (home, path) = home();
    let mut store = Store::open(&path, None).unwrap();
    store.create_session(&session("s")).unwrap();
    (home, path)
}

#[test]
fn a_link_beside_the_file_is_refused() {
    for suffix in ["-wal", "-shm"] {
        let (home, path) = home();
        let target = home.path().join("target");
        fs::write(&target, "mine").unwrap();
        fs::set_permissions(&target, Permissions::from_mode(0o666)).unwrap();
        symlink(&target, home.path().join(format!("state.db{suffix}"))).unwrap();
        let error = Store::open(&path, None).unwrap_err();
        assert!(matches!(error, StoreError::File { source, .. }
            if source.to_string() == "it is a link that this user did not make"));
        assert_eq!(fs::read(&target).unwrap(), b"mine");
        assert_eq!(rights(&target), 0o666);
    }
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
    assert!(has_check_sum(AssistantMessage::new("answer").into()));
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
         VALUES ('s', 'user', 'text', 8.4e252, -918273645, '\"private\"', '{\"private\": 1}')",
    )
    .unwrap();
    let row_id = conn.last_insert_rowid();
    let store = Store::open(&path, None).unwrap();
    let log = log_of(&home, || {
        store.messages(&id("s")).unwrap();
    });
    for column in ["token_count", "timestamp", "tool_calls", "tool_call_uids"] {
        assert!(log.contains(column), "{column} is missing in: {log}");
    }
    assert!(log.contains(&format!("id={row_id}")), "{log}");
    for private in ["private", "8.4", "918273645"] {
        assert!(!log.contains(private), "{log}");
    }
}

/// Runs the work and returns what it wrote to the log.
fn log_of(home: &TempDir, work: impl FnOnce()) -> String {
    let path = home.path().join("log");
    let subscriber = tracing_subscriber::fmt()
        .without_time()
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
        "UPDATE sessions SET started_at = 8.4e252, ended_at = 8.4e252,
         message_count = -918273645, tool_call_count = -918273645 WHERE id = 'damaged'",
        [],
    )
    .unwrap();
    let log = log_of(&home, || {
        for name in ["s", "damaged"] {
            assert_eq!(store.session(&id(name)).unwrap().unwrap().ended_at, None);
        }
    });
    assert_eq!(log.lines().count(), 4, "{log}");
    for column in ["started_at", "ended_at", "message_count", "tool_call_count"] {
        assert!(log.contains(column), "{log}");
    }
    assert!(log.contains("WARN") && log.contains("damaged"), "{log}");
    assert!(log.contains("id=damaged"), "{log}");
    for private in ["8.4", "918273645"] {
        assert!(!log.contains(private), "{log}");
    }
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

#[test]
fn a_dangling_owner_link_is_refused_without_creating_its_target() {
    let (home, path) = home();
    let target = home.path().join("unmounted.db");
    symlink(&target, &path).unwrap();
    assert!(matches!(
        Store::open(&path, None),
        Err(StoreError::File { .. })
    ));
    assert!(!target.exists());
}

#[test]
fn scalar_integers_must_fit_sqlite_but_json_integers_need_not() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    for number in [9_223_372_036_854_775_809_u64, u64::MAX] {
        let message = user(json!(number));
        assert!(matches!(
            store.append(&id("s"), &message),
            Err(StoreError::ContentIntegerOutOfRange)
        ));
        let group = [BatchMessage::from(user("first")), message.into()];
        assert!(matches!(
            store.append_batch(&id("s"), &group),
            Err(StoreError::ContentIntegerOutOfRange)
        ));
        assert_eq!(store.messages(&id("s")).unwrap(), Vec::new());
        assert_eq!(store.session(&id("s")).unwrap().unwrap().message_count, 0);
    }
    let contents = [
        json!(i64::MIN),
        json!(i64::MAX),
        json!([u64::MAX]),
        json!({"n": u64::MAX}),
    ];
    for content in &contents {
        store.append(&id("s"), &user(content.clone())).unwrap();
    }
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages.len(), 4);
    for (message, expected) in messages.iter().zip([
        UserMessage::new(i64::MIN.to_string()),
        UserMessage::new(i64::MAX.to_string()),
        UserMessage::new(json!([u64::MAX])),
        UserMessage::new(json!({"n": u64::MAX})),
    ]) {
        assert_eq!(message.body, expected.into());
    }
}

#[test]
fn scalar_floats_use_the_sqlite_librarys_text_spelling() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let oracle = Connection::open_in_memory().unwrap();
    oracle
        .execute_batch("CREATE TABLE spelling (value TEXT)")
        .unwrap();
    for number in [
        0.1 + 0.2,
        1e16,
        5e-324,
        100.0,
        1.0 / 3.0,
        f64::MIN_POSITIVE,
        f64::MAX,
        9_007_199_254_740_993.0,
    ] {
        oracle.execute("DELETE FROM spelling", []).unwrap();
        oracle
            .execute("INSERT INTO spelling VALUES (?)", [number])
            .unwrap();
        let expected: String = oracle
            .query_one("SELECT value FROM spelling", [], |row| row.get(0))
            .unwrap();
        store.append(&id("s"), &user(json!(number))).unwrap();
        assert_eq!(
            store.messages(&id("s")).unwrap().last().unwrap().body,
            UserMessage::new(expected).into()
        );
    }
}

#[test]
fn provider_values_round_trip_and_damaged_text_survives() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    for provider in [
        ProviderJson::Value(json!([{"encrypted_content": "x".repeat(120_000)}])),
        ProviderJson::Text("{damaged".to_owned()),
    ] {
        let message = AssistantMessage {
            reasoning: Reasoning {
                details: Some(provider.clone()),
                codex_reasoning_items: Some(provider.clone()),
                codex_message_items: Some(provider),
                ..Reasoning::default()
            },
            ..AssistantMessage::new("answer")
        };
        store.append(&id("s"), &message.clone().into()).unwrap();
        assert_eq!(
            store.messages(&id("s")).unwrap().last().unwrap().body,
            message.into()
        );
    }
}

#[test]
fn provider_text_is_not_encoded_twice_when_copied() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let text = "[{ \"type\": \"reasoning\", \"text\": \"kept\" }]";
    let provider = ProviderJson::Text(text.to_owned());
    let message = AssistantMessage {
        reasoning: Reasoning {
            details: Some(provider.clone()),
            codex_reasoning_items: Some(provider.clone()),
            codex_message_items: Some(provider),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    store.append(&id("s"), &message.into()).unwrap();
    let conn = Connection::open(&path).unwrap();
    let columns = [
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
    ];
    let values: Vec<String> = columns
        .iter()
        .map(|column| {
            conn.query_one(&format!("SELECT {column} FROM messages"), [], |row| {
                row.get(0)
            })
            .unwrap()
        })
        .collect();
    assert_eq!(values, vec![text; 3]);
    let copied = AssistantMessage {
        reasoning: Reasoning {
            details: Some(ProviderJson::Text(values[0].clone())),
            codex_reasoning_items: Some(ProviderJson::Text(values[1].clone())),
            codex_message_items: Some(ProviderJson::Text(values[2].clone())),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    store.append(&id("s"), &copied.into()).unwrap();
    let read = store.messages(&id("s")).unwrap();
    assert_eq!(read[0].body, read[1].body);
    let expected = ProviderJson::Value(json!([{"type": "reasoning", "text": "kept"}]));
    let answer = AssistantMessage {
        reasoning: Reasoning {
            details: Some(expected.clone()),
            codex_reasoning_items: Some(expected.clone()),
            codex_message_items: Some(expected),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    assert_eq!(read[1].body, answer.into());
    for column in columns {
        let stored: Vec<String> = conn
            .prepare(&format!("SELECT {column} FROM messages ORDER BY id"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(stored, vec![text; 2]);
    }
}

#[test]
fn a_read_checkpoint_still_replaces_older_checkpoints() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let message = AssistantMessage {
        reasoning: Reasoning {
            codex_reasoning_items: Some(ProviderJson::Value(
                json!([{"type": "compaction", "encrypted_content": "checkpoint"}]),
            )),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    store
        .append_batch(&id("s"), &[message.clone().into()])
        .unwrap();
    let read = store.messages(&id("s")).unwrap().remove(0);
    store
        .append_batch(&id("s"), &[NewMessage::from(read.body).into()])
        .unwrap();
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages[0].body, AssistantMessage::new("answer").into());
    assert_eq!(messages[1].body, message.into());
}

#[test]
fn unknown_blob_columns_do_not_change_the_messages() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    store.append(&id("s"), &user("hello")).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("ALTER TABLE messages ADD COLUMN future_blob BLOB; UPDATE messages SET future_blob = x'fffe';").unwrap();
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].body, UserMessage::new("hello").into());
    assert!(matches!(&messages[0].body, Message::User(message)
        if serde_json::to_string(&message.content).unwrap() == r#""hello""#));
}

#[test]
fn a_settled_open_leaves_the_database_unchanged() {
    let (_home, path) = home_with_session();
    let before = fs::read(&path).unwrap();
    let observer = Connection::open(&path).unwrap();
    let version = || {
        observer
            .query_one::<i64, _, _>("PRAGMA data_version", [], |row| row.get(0))
            .unwrap()
    };
    let previous = version();
    for _ in 0..2 {
        let store = Store::open(&path, None).unwrap();
        assert!(store.session(&id("s")).unwrap().is_some());
    }
    assert_eq!(version(), previous);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_settled_open_does_not_wait_for_another_writer() {
    use std::time::{Duration, Instant};

    let (_home, path) = home_with_session();
    let writer = Connection::open(&path).unwrap();
    writer
        .execute_batch(
            "BEGIN IMMEDIATE; UPDATE state_meta SET value = value WHERE key = 'nonexistent'",
        )
        .unwrap();
    let started = Instant::now();
    let store = Store::open(&path, None).unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(store.session(&id("s")).unwrap().is_some());
    writer.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn text_only_appends_leave_damaged_tool_counts_unchanged() {
    for batched in [false, true] {
        let (_home, path) = home_with_session();
        let mut store = Store::open(&path, None).unwrap();
        let conn = Connection::open(&path).unwrap();
        conn.execute(
            "UPDATE sessions SET tool_call_count = '7x' WHERE id = 's'",
            [],
        )
        .unwrap();
        if batched {
            store
                .append_batch(&id("s"), &[user("one").into(), user("two").into()])
                .unwrap();
        } else {
            store.append(&id("s"), &user("one")).unwrap();
        }
        let stored: String = conn
            .query_one(
                "SELECT tool_call_count FROM sessions WHERE id = 's'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, "7x");
        let session = store.session(&id("s")).unwrap().unwrap();
        let messages = if batched { 2 } else { 1 };
        assert_eq!(
            (session.message_count, session.tool_call_count),
            (messages, 0)
        );
        conn.execute("UPDATE sessions SET tool_call_count = 7 WHERE id = 's'", [])
            .unwrap();
        let answer = AssistantMessage {
            tool_calls: vec![json!({"id": "a"}).into(), json!({"id": "b"}).into()],
            ..AssistantMessage::new("tools")
        };
        if batched {
            store.append_batch(&id("s"), &[answer.into()]).unwrap();
        } else {
            store.append(&id("s"), &answer.into()).unwrap();
        }
        let session = store.session(&id("s")).unwrap().unwrap();
        assert_eq!(
            (session.message_count, session.tool_call_count),
            (messages + 1, 9)
        );
    }
}

fn saved_identity(
    store: &mut Store,
    conn: &Connection,
    mut message: NewMessage,
    batched: bool,
) -> Option<Vec<u8>> {
    message.timestamp = Some(Timestamp::try_from(1.0).unwrap());
    let row = if batched {
        store.append_batch(&id("s"), &[message.into()]).unwrap()[0].id
    } else {
        store.append(&id("s"), &message).unwrap()
    };
    conn.query_one(
        "SELECT display_identity FROM messages WHERE id = ?",
        [row.get()],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn summary_requests_get_no_identity_only_for_user_messages() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let conn = Connection::open(&path).unwrap();
    let end =
        "--- END OF CONTEXT SUMMARY — respond to the message below, not the summary above ---";
    let delimiter = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";
    for batched in [false, true] {
        for prefix in [
            "[CONTEXT COMPACTION — REFERENCE ONLY]",
            "[CONTEXT SUMMARY]:",
        ] {
            for merged in [false, true] {
                let (head, tail) = if merged {
                    (format!("request{delimiter}\u{1c} {prefix}"), "summary")
                } else {
                    (format!("\u{1c} {prefix}"), end)
                };
                let text = format!("{head}\n{tail}");
                for content in [
                    Content::from(text),
                    Content::from(json!([
                        {"type": "text", "text": head}, "", {"text": null},
                        {"type": "image", "url": "image"}, tail
                    ])),
                ] {
                    assert_eq!(
                        saved_identity(&mut store, &conn, user(content.clone()), batched),
                        None
                    );
                    let others: [Message; 4] = [
                        AssistantMessage::new(content.clone()).into(),
                        SystemMessage::new(content.clone()).into(),
                        ToolMessage::new(content.clone()).into(),
                        OtherMessage::new(Role::from("custom"), content).into(),
                    ];
                    for body in others {
                        assert!(saved_identity(&mut store, &conn, body.into(), batched).is_some());
                    }
                }
            }
        }
        for text in [
            "[CONTEXT SUMMARY]: no end mark",
            "[CONTEXT COMPACTION — REFERENCE ONLY] no end mark",
            "request[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW] quoted[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW][CONTEXT SUMMARY]: summary",
            "request[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]no handoff",
        ] {
            for content in [Content::from(text), Content::from(json!([{"text": text}]))] {
                assert!(saved_identity(&mut store, &conn, user(content), batched).is_some());
            }
        }
        assert!(
            saved_identity(
                &mut store,
                &conn,
                user(json!({"text": format!("[CONTEXT SUMMARY]: {end}")})),
                batched
            )
            .is_some()
        );
    }
}

#[test]
fn quoted_summary_marks_keep_the_python_display_identity() {
    let (_home, path) = home_with_session();
    let mut store = Store::open(&path, None).unwrap();
    let conn = Connection::open(&path).unwrap();
    let cases = [
        (
            "What does --- END OF CONTEXT SUMMARY — respond to the message below, not the summary above --- mean?",
            "5e4b7c862720c7771ad82638122998232d0b35d56a2c980a8e4874cd3684c695",
            "e720f7c52b197de280dac70cdb0254d77af145f0e201e286c63ab0b5de86ed00",
        ),
        (
            "What does [END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW] mean?",
            "c149a1bbe4c47e6380dcb3c6a76e6fc0a8808fb03f6835a4ec5008b8994d621d",
            "b9cb7e6fff81bd138b0dd69830f1d469ee3f4b193a09347094dd9c9c100fb288",
        ),
    ];
    for batched in [false, true] {
        for (text, plain_hash, parts_hash) in cases {
            for (content, expected) in [
                (Content::from(text), plain_hash),
                (
                    Content::from(json!([{"type": "text", "text": text}])),
                    parts_hash,
                ),
            ] {
                let identity = saved_identity(&mut store, &conn, user(content), batched).unwrap();
                assert_eq!(base16ct::lower::encode_string(&identity), expected);
            }
        }
    }
}
