//! Direct checks of the database file, concurrent writers and damage.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{BTreeSet, HashSet},
    env,
    fs::{self, Permissions},
    io::{BufRead, BufReader, Lines, Write, stdin},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{ChildStdout, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use ferrmes_storage::{Store, StoreError, StoreOptions};
use ferrmes_types::{
    AssistantMessage, BatchMessage, CallUids, Content, Effect, Message, MessageDetails, MessageId,
    MessageUid, NewMessage, NewSession, OtherMessage, ProviderJson, Reasoning, Role, SessionId,
    Source, StoredValue, SystemMessage, Timestamp, ToolCall, ToolCallUid, ToolMessage, UserMessage,
    Wtf8Buf,
};
use rusqlite::Connection;
use serde_json::json;
use tempfile::TempDir;

fn home() -> (TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    (home, path)
}

fn open(path: &Path) -> Result<Store, StoreError> {
    Store::open(path, StoreOptions::default())
}

fn open_profile(path: &Path, profile: &str) -> Result<Store, StoreError> {
    let options = StoreOptions {
        profile: Some(profile.to_owned()),
        ..StoreOptions::default()
    };
    Store::open(path, options)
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
    let mut store = open(&path).unwrap();
    store.create_session(&session("s")).unwrap();
    let files = ["state.db", "state.db-wal", "state.db-shm"].map(|name| home.path().join(name));
    for file in &files {
        assert_eq!(rights(file), 0o600, "{}", file.display());
        fs::set_permissions(file, Permissions::from_mode(0o644)).unwrap();
    }
    // The log and its index stay there while this connection is open. Another store would share the open file.
    let other = Connection::open(&path).unwrap();
    other
        .query_row("SELECT 1 FROM sessions", [], |_| Ok(()))
        .unwrap();
    store.close().unwrap();
    let _second = open(&path).unwrap();
    for file in &files {
        assert_eq!(rights(file), 0o600, "{}", file.display());
    }
}

#[test]
fn the_owner_can_keep_the_file_in_another_place() {
    let (_home, path) = home();
    let (_other_home, real) = home_with_session();
    symlink(&real, &path).unwrap();
    let store = open(&path).unwrap();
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
    // The answer of Hermes, where `acquire` looks at the link before all else.
    assert_eq!(
        open(&path).unwrap_err().to_string(),
        format!(
            "[Errno {}] Too many levels of symbolic links: '{}'",
            rustix::io::Errno::LOOP.raw_os_error(),
            path.display()
        )
    );
    assert_eq!(
        fs::metadata(target).unwrap().permissions().mode(),
        before.permissions().mode()
    );
    assert_eq!(fs::read(target).unwrap(), bytes);
}

fn home_with_session() -> (TempDir, PathBuf) {
    let (home, path) = home();
    let mut store = open(&path).unwrap();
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
        let error = open(&path).unwrap_err();
        assert!(matches!(error, StoreError::File { source, .. }
            if source.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error())));
        assert_eq!(fs::read(&target).unwrap(), b"mine");
        assert_eq!(rights(&target), 0o666);
    }
}

/// A lock is worth a wait, and other errors are not.
#[test]
fn an_error_that_is_no_lock_comes_at_once() {
    let (_home, path) = home();
    fs::create_dir(&path).unwrap();
    let start = Instant::now();
    assert!(matches!(open(&path), Err(StoreError::Sqlite(_))));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn an_open_makes_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("new").join("home").join("state.db");
    open(&path).unwrap().create_session(&session("s")).unwrap();
    assert!(path.is_file());
}

#[test]
fn a_file_that_is_no_database_moves_aside_and_keeps_its_content() {
    for (kind, content) in [
        ("notadb", "This is not a database. ".repeat(100)),
        ("zeroed", String::new()),
        ("zeroed", "\0".repeat(4096)),
    ] {
        let (home, path) = home();
        fs::write(&path, &content).unwrap();
        let mut store = open(&path).unwrap();
        store.create_session(&session("s")).unwrap();
        let start = format!("state.db.{kind}-");
        let moved: Vec<_> = fs::read_dir(home.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_str().unwrap();
                name.starts_with(&start) && path.extension().is_some_and(|end| end == "bak")
            })
            .collect();
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!(fs::read_to_string(&moved[0]).unwrap(), content);
    }
}

/// `store_oracle.py` writes the file with the tables that Hermes makes. The order is the order in the file.
#[test]
fn a_new_file_has_the_tables_of_hermes() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    let objects: Vec<(String, String)> = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY rowid")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let is_part_of_index = |name: &str| {
        objects.iter().any(|(index, sql)| {
            sql.starts_with("CREATE VIRTUAL TABLE")
                && name.strip_prefix(&format!("{index}_")).is_some_and(|part| {
                    ["data", "idx", "content", "docsize", "config"].contains(&part)
                })
        })
    };
    let own = objects
        .iter()
        .filter(|(name, _)| !name.starts_with("sqlite_") && !is_part_of_index(name));
    let script: Vec<_> = own.map(|(_, sql)| format!("{sql};")).collect();
    let of_hermes = include_str!("hermes/tables.sql");
    let (_header, of_hermes) = of_hermes.split_once("\n\n").unwrap();
    assert_eq!(script.join("\n"), of_hermes.trim_end());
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
    assert_eq!(
        (generation.len(), number),
        (32, (start % 0x8000_0000).max(1))
    );
}

#[test]
fn an_existing_file_gets_a_write_ahead_log() {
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
    let mut store = open(&path).unwrap();
    store.append(&id("s"), &user("hello")).unwrap();
    assert_eq!(journal(""), "wal");
}

/// The file for a program that [`two_programs_can_make_the_same_file_at_the_same_time`] starts.
const FILE: &str = "FERRMES_NEW_FILE";

/// `test_concurrent_openers_zero_byte_startup_serialization` in `tests/persistence_sqlite/core/test_zeroed_state_db.py` of
/// Hermes.
#[test]
fn two_programs_can_make_the_same_file_at_the_same_time() {
    if let Some(path) = env::var_os(FILE) {
        let mut line = String::new();
        println!("ready");
        stdin().read_line(&mut line).unwrap();
        let store = open(Path::new(&path)).unwrap();
        assert_eq!(store.session(&id("s")).unwrap(), None);
        println!("open");
        stdin().read_line(&mut line).unwrap();
        return;
    }
    let (home, path) = home();
    let mut programs = [(), ()].map(|()| {
        let mut program = Command::new(env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "--quiet"])
            .arg("two_programs_can_make_the_same_file_at_the_same_time")
            .env(FILE, &path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(program.stdout.take().unwrap()).lines();
        (program, output)
    });
    let wait_for = |output: &mut Lines<BufReader<ChildStdout>>, word: &str| {
        assert!(output.any(|line| line.unwrap().ends_with(word)), "{word}");
    };
    for (_, output) in &mut programs {
        wait_for(output, "ready");
    }
    for (program, _) in &mut programs {
        writeln!(program.stdin.as_mut().unwrap(), "go").unwrap();
    }
    // The last close deletes the log, and an open at this moment fails, as in Hermes. So both stay open until here.
    for (_, output) in &mut programs {
        wait_for(output, "open");
    }
    let conn = Connection::open(&path).unwrap();
    let versions = conn.query_one("SELECT count(*) FROM schema_version", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(versions.unwrap(), 1);
    drop(conn);
    for (mut program, _) in programs {
        drop(program.stdin.take());
        assert!(program.wait().unwrap().success());
    }
    // No opener took the new file of the other one for a damaged file, and moved it away.
    let names = fs::read_dir(home.path()).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let moved: Vec<String> = names
        .filter(|name| name.starts_with("state.db.zeroed-"))
        .collect();
    assert_eq!(moved, [""; 0]);
    assert!(fs::read(&path).unwrap().starts_with(b"SQLite format 3\0"));
}

#[test]
fn many_writers_lose_nothing() {
    const WRITERS: usize = 8;
    const MESSAGES: usize = 25;
    let (_home, path) = home_with_session();
    // It stays open, so no writer closes the file for all.
    let store = open(&path).unwrap();
    let ids: Vec<MessageId> = thread::scope(|scope| {
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let path = &path;
                scope.spawn(move || {
                    let mut store = open(path).unwrap();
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
    let messages = store.messages(&id("s")).unwrap();
    let count = store.session(&id("s")).unwrap().unwrap().message_count;
    assert_eq!(messages.len(), WRITERS * MESSAGES);
    assert_eq!(count.map(usize::try_from), Some(Ok(WRITERS * MESSAGES)));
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
    let mut store = open(&path).unwrap();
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
    let session = store.session(&id("s")).unwrap().unwrap();
    assert_eq!(session.message_count, Some(1));
}

#[test]
fn the_caller_gets_what_the_store_gave_to_each_message() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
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
    let answered_call = appended[2].links.answered_call.clone().unwrap();
    let calls = [("call_1".into(), CallUids::One(answered_call))];
    assert_eq!(appended[1].links.tool_calls, calls.into());
}

#[test]
fn surrogate_halves_in_json_return_as_typed_links() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
    let half = Wtf8Buf::from_wide(&[0xd800]);
    let mut item = BatchMessage::from(AssistantMessage {
        tool_calls: vec![ToolCall::from(json!({"id": "z"}))],
        ..AssistantMessage::default()
    });
    item.links.absorbed = vec![
        MessageUid::new(half.clone()).unwrap(),
        MessageUid::new("b").unwrap(),
    ];
    let uid = ToolCallUid::new(half).unwrap();
    item.links.tool_calls = [
        (
            "y".into(),
            CallUids::Each(vec![uid.clone(), ToolCallUid::new("k").unwrap()]),
        ),
        ("z".into(), CallUids::One(uid)),
    ]
    .into();
    store
        .append_batch(&id("s"), std::slice::from_ref(&item))
        .unwrap();
    let read = store.messages(&id("s")).unwrap().remove(0);
    assert_eq!(read.links, item.links);
    assert!(read.unusual.is_empty());
}

/// Hermes adds the check sum to these messages itself. A wrong one would stay.
#[test]
fn a_message_with_its_own_rule_gets_no_check_sum() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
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

/// `hermes/main.rs` compares the values with Hermes. This shows where a program finds them.
#[test]
fn an_unusual_value_comes_beside_the_usual_ones() {
    let (_home, path) = home_with_session();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO messages (session_id, role, content, timestamp, token_count, tool_name)
         VALUES ('s', 'tool', 'text', 'not a time', 'many', x'ff');
         UPDATE sessions SET message_count = 1.5, model = 'm' WHERE id = 's';",
    )
    .unwrap();
    let store = open(&path).unwrap();
    let message = store.messages(&id("s")).unwrap().remove(0);
    assert_eq!(message.body, ToolMessage::new("text").into());
    assert_eq!(message.timestamp, None);
    let unusual = [
        ("timestamp", StoredValue::Text("not a time".to_owned())),
        ("token_count", StoredValue::Text("many".to_owned())),
        ("tool_name", StoredValue::Bytes(vec![0xFF])),
    ];
    assert_eq!(message.unusual, unusual.into());
    let session = store.session(&id("s")).unwrap().unwrap();
    assert_eq!(session.details.model.as_deref(), Some("m"));
    assert_eq!(session.message_count, None);
    let unusual = [("message_count", StoredValue::Real(1.5))];
    assert_eq!(session.unusual, unusual.into());
}

#[test]
fn the_same_chat_in_two_homes_is_two_chats() {
    let (_home, path) = home();
    let (_other_home, other_path) = home();
    let mut store = open_profile(&path, "default").unwrap();
    let mut other = open_profile(&other_path, "writer").unwrap();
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
    let mut store = open(&path).unwrap();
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
    let mut store = open(&path).unwrap();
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
    assert!(matches!(open(&path), Err(StoreError::File { .. })));
    assert!(!target.exists());
}

#[test]
fn scalar_integers_must_fit_sqlite_but_json_integers_need_not() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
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
        let session = store.session(&id("s")).unwrap().unwrap();
        assert_eq!(session.message_count, Some(0));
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
    let mut store = open(&path).unwrap();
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
fn provider_values_and_damaged_text_are_read_as_text() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
    let payload = "x".repeat(120_000);
    for (provider, expected) in [
        (
            ProviderJson::Value(json!([{"encrypted_content": payload}]).into()),
            format!(r#"[{{"encrypted_content": "{payload}"}}]"#),
        ),
        (
            ProviderJson::Text("{damaged".to_owned()),
            "{damaged".to_owned(),
        ),
    ] {
        store
            .append(&id("s"), &with_provider(provider).into())
            .unwrap();
        assert_eq!(
            store.messages(&id("s")).unwrap().last().unwrap().body,
            with_provider(ProviderJson::Text(expected)).into()
        );
    }
}

fn with_provider(provider: ProviderJson) -> AssistantMessage {
    AssistantMessage {
        reasoning: Reasoning {
            details: Some(provider.clone()),
            codex_reasoning_items: Some(provider.clone()),
            codex_message_items: Some(provider),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    }
}

#[test]
fn provider_text_is_not_encoded_twice_when_copied() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
    let text = "[{ \"type\": \"reasoning\", \"text\": \"kept\" }]";
    let message = with_provider(ProviderJson::Text(text.to_owned()));
    store.append(&id("s"), &message.clone().into()).unwrap();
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
    // Another program can have written the text, so its spaces are not those of Hermes. They stay.
    let read = store.messages(&id("s")).unwrap().remove(0);
    assert_eq!(read.body, message.into());
    store
        .append(&id("s"), &NewMessage::from(read.body))
        .unwrap();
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
fn copying_a_read_checkpoint_keeps_both_checkpoints() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
    let text = r#"[{"type": "compaction", "encrypted_content": "checkpoint"}]"#;
    let message = |items| AssistantMessage {
        reasoning: Reasoning {
            codex_reasoning_items: Some(items),
            ..Reasoning::default()
        },
        ..AssistantMessage::new("answer")
    };
    let items = ProviderJson::Value(ferrmes_types::Json::parse(text).unwrap());
    store
        .append_batch(&id("s"), &[message(items).into()])
        .unwrap();
    let read = store.messages(&id("s")).unwrap().remove(0);
    store
        .append_batch(&id("s"), &[NewMessage::from(read.body).into()])
        .unwrap();
    let messages = store.messages(&id("s")).unwrap();
    let expected = Message::from(message(ProviderJson::Text(text.to_owned())));
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].body, expected);
    assert_eq!(messages[1].body, expected);
}

#[test]
fn unknown_blob_columns_do_not_change_the_messages() {
    let (_home, path) = home_with_session();
    let mut store = open(&path).unwrap();
    store.append(&id("s"), &user("hello")).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("ALTER TABLE messages ADD COLUMN future_blob BLOB; UPDATE messages SET future_blob = x'fffe';").unwrap();
    let messages = store.messages(&id("s")).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].body, UserMessage::new("hello").into());
    assert!(messages[0].unusual.is_empty());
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
        let store = open(&path).unwrap();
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
    let store = open(&path).unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(store.session(&id("s")).unwrap().is_some());
    writer.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn text_only_appends_leave_damaged_tool_counts_unchanged() {
    for batched in [false, true] {
        let (_home, path) = home_with_session();
        let mut store = open(&path).unwrap();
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
            (Some(messages), None)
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
            (Some(messages + 1), Some(9))
        );
    }
}

fn saved_identity(
    store: &mut Store,
    conn: &Connection,
    mut message: NewMessage,
    batched: bool,
) -> Option<Vec<u8>> {
    message.timestamp = Some(Timestamp::from_secs_f64(1.0));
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
    let mut store = open(&path).unwrap();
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
    let mut store = open(&path).unwrap();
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
