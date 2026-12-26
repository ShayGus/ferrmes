//! Random steps for the file: stores of this program and other programs use it, and it gets lost or damaged. A difference
//! from Hermes becomes a case of `file_cases.json`, so that the usual test has it without Hermes.

#[path = "../../../tests/hermes/oracle.rs"]
mod oracle;

use proptest::{collection::vec, prelude::*, sample::select};
use serde_json::{Value, json};

use super::run_in_new_program;

use oracle::assert_same_as_in_hermes;

const FILE: &str = "state.db";

/// Changes of the file by another program. Some of them are damage.
const CHANGES: [&str; 31] = [
    "INSERT INTO messages (session_id, role, content, timestamp) VALUES ('s', 'user', 'one two', 1.0)",
    "DELETE FROM messages",
    "UPDATE messages SET content = 'three'",
    "VACUUM",
    "PRAGMA journal_mode = DELETE",
    "PRAGMA journal_mode = WAL",
    "PRAGMA wal_checkpoint(TRUNCATE)",
    "PRAGMA application_id = 0",
    "PRAGMA application_id = 7",
    "DROP INDEX idx_sessions_source",
    "DROP INDEX idx_messages_session",
    "ALTER TABLE sessions DROP COLUMN pinned",
    "ALTER TABLE messages DROP COLUMN api_content",
    "ALTER TABLE messages ADD COLUMN more TEXT",
    "DROP TABLE system_prompts",
    "DROP TABLE schema_version",
    "DELETE FROM schema_version",
    "DELETE FROM state_meta",
    "INSERT OR REPLACE INTO state_meta VALUES ('fts_stale', '1')",
    "INSERT OR REPLACE INTO state_meta VALUES ('fts_storage_version', '2')",
    "INSERT OR REPLACE INTO state_meta VALUES ('db_file_generation', '0123456789abcdef')",
    "DROP TRIGGER messages_fts_insert",
    "DROP TRIGGER messages_fts_trigram_delete",
    "DROP TABLE messages_fts",
    "DROP TABLE messages_fts_trigram",
    "DROP VIEW messages_fts_src",
    "UPDATE messages_fts_data SET block = X'DEADBEEFDEADBEEFDEADBEEFDEADBEEF'",
    "UPDATE messages_fts_trigram_data SET block = X'DEADBEEFDEADBEEFDEADBEEFDEADBEEF'",
    "DELETE FROM messages_fts_docsize",
    "PRAGMA writable_schema = ON; DELETE FROM sqlite_master WHERE name = 'messages_fts'; PRAGMA writable_schema = RESET",
    "PRAGMA writable_schema = ON; INSERT INTO sqlite_master SELECT * FROM sqlite_master WHERE name = 'messages_fts'",
];

/// What an older Hermes left in a file. Hermes changes it at the next open.
const OLDER: [&str; 15] = [
    "UPDATE schema_version SET version = 15",
    "UPDATE schema_version SET version = 19",
    "UPDATE schema_version SET version = 24",
    "UPDATE schema_version SET version = 29",
    "UPDATE schema_version SET version = 34",
    "UPDATE sessions SET system_prompt = 'old prompt', input_tokens = 3",
    "UPDATE sessions SET source = 'subagent', parent_session_id = (SELECT MIN(id) FROM sessions) WHERE id = 't'",
    "UPDATE messages SET message_uid = NULL; DELETE FROM state_meta WHERE key = 'message_uid_backfill'",
    "DROP INDEX idx_sessions_title_unique; UPDATE sessions SET title = 'same'",
    r#"UPDATE sessions SET session_key = 'k', model_config = '{"_delegate_from": "x", "_reset_from": "y"}'"#,
    r#"DELETE FROM state_meta WHERE key = 'legacy_refusal_repair'; INSERT INTO messages (session_id, role, content, timestamp, display_kind, display_metadata) VALUES ('s', 'assistant', 'refused', 2.0, 'failed_turn', '{"error_surface": {"code": "content_policy_blocked"}}')"#,
    "INSERT OR REPLACE INTO state_meta VALUES ('fts_tool_full_content_high_water', '1')",
    "INSERT OR REPLACE INTO state_meta VALUES ('fts_rebuild_high_water', '2'), ('fts_rebuild_progress', '1')",
    "INSERT OR REPLACE INTO state_meta VALUES ('fts_rebuild_high_water', '2')",
    "CREATE TABLE fts_v22_trash_a (id INTEGER PRIMARY KEY, block BLOB); INSERT INTO fts_v22_trash_a VALUES (1, 'x'), (5, 'y')",
];
/// The scripts in `old_files` that give one part of a file an older form.
const OLD_PARTS: [&str; 8] = [
    "all_sources_in_substring_index",
    "calls_in_substring_index",
    "chinese_index",
    "inline_index",
    "no_index",
    "raw_word_index",
    "routing_without_scope",
    "usage_without_task",
];

/// What the file has at the end.
const QUERIES: [&str; 7] = [
    "SELECT type, name FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
    "SELECT key FROM state_meta ORDER BY key",
    "SELECT id, source, message_count FROM sessions ORDER BY id",
    "SELECT id, session_id, role, content FROM messages ORDER BY id",
    "SELECT rowid FROM messages_fts WHERE messages_fts MATCH 'one OR two OR three' ORDER BY rowid",
    "SELECT rowid FROM messages_fts_trigram WHERE messages_fts_trigram MATCH 'one OR two OR three' ORDER BY rowid",
    "SELECT journal_mode FROM pragma_journal_mode",
];

#[test]
#[ignore = "needs Hermes, see test-kit/README.md"]
fn random_steps_leave_the_same_file_as_in_hermes() {
    let steps = vec(steps(), 1..=8).prop_map(|steps| steps.concat());
    assert_same_as_in_hermes(
        steps,
        whole_case,
        |case| run_in_new_program(case, false),
        |_| {},
    );
}

/// The steps between a start that most of them need, and a look at what they left.
fn whole_case(steps: Vec<Value>) -> Value {
    let start = [json!({"open": "a"}), json!({"create": ["a", "s"]})];
    let mut end = vec![
        json!({"close": "a"}),
        json!({"close": "b"}),
        json!({"files": ""}),
    ];
    end.extend(QUERIES.map(|query| json!({"query": [FILE, query]})));
    let steps = close_before_open(leave_out_effects_of_log_size(steps));
    let steps = [&start, &*steps, &end].concat();
    json!({"name": "random", "steps": steps})
}

/// A change that `SQLite` itself does not make in this way.
fn is_file_change(step: &Value) -> bool {
    let change = &step["can_fail"];
    match change["sql"][1].as_str() {
        Some(change) => change.contains("writable_schema"),
        None => change.is_object() && change.get("hold").or(change.get("old")).is_none(),
    }
}

/// The `SQLite` of Hermes writes some more pages into the log than the newer one of this package, for example for a value
/// that stays the same. Nobody sees that in a file that works. But damage can go away with a new start of the log, and
/// that can come one write earlier or later then.
fn leave_out_effects_of_log_size(mut steps: Vec<Value>) -> Vec<Value> {
    if let Some(start) = steps.iter().position(|step| step.get("optimize").is_some()) {
        let later = steps.split_off(start);
        steps.extend(later.into_iter().filter(|step| !is_file_change(step)));
    }
    let is_log_damage = |step: &Value| step["can_fail"]["flip_at"][0] == "state.db-wal";
    // ferrmes-7th.32 is open: many messages put the new number from the log into the file one message earlier in Hermes,
    // and only a number in the file stops the writes.
    let is_new_number = |step: &Value| {
        let change = step["can_fail"]["sql"][1].as_str();
        change.is_some_and(|change| change.contains("application_id"))
    };
    if steps
        .iter()
        .any(|step| is_log_damage(step) || is_new_number(step))
    {
        for step in &mut steps {
            if let Some(count) = step.pointer_mut("/append/3") {
                *count = json!(1);
            }
        }
    }
    steps
}

/// A store closes before another one gets its name. Python closes the old one at a time that nobody knows.
fn close_before_open(steps: Vec<Value>) -> Vec<Value> {
    let steps = steps.into_iter().flat_map(|step| {
        let close = step["open_for"].get(0).map(|store| json!({"close": store}));
        [close, Some(step)].into_iter().flatten()
    });
    steps.collect()
}

/// One step, or some that belong together. No store gets time to wait for others, or the test would take hours.
fn steps() -> impl Strategy<Value = Vec<Value>> {
    let single = || prop_oneof![5 => of_store(), 1 => of_program(), 4 => of_others()];
    let while_open = vec(single(), 1..=3).prop_map(|steps| {
        let start = json!({"program": "p"});
        [&[start], &*steps, &[json!({"end": "p"})]].concat()
    });
    let while_locked = (
        select(vec!["BEGIN IMMEDIATE", "BEGIN EXCLUSIVE"]),
        store(),
        any::<bool>(),
    )
        .prop_map(|(lock, store, is_open)| {
            let work = if is_open {
                json!({"write_for": [store, 0]})
            } else {
                json!({"open_for": [store, 0]})
            };
            vec![
                json!({"can_fail": {"hold": ["h", lock]}}),
                work,
                json!({"end": "h"}),
            ]
        });
    let new_file = select(vec!["", "no database"]).prop_map(|text| {
        vec![
            json!({"can_fail": {"remove": FILE}}),
            json!({"can_fail": {"write": [FILE, text]}}),
        ]
    });
    prop_oneof![
        16 => single().prop_map(|step| vec![step]),
        2 => while_open,
        2 => while_locked,
        1 => new_file,
    ]
}

fn store() -> impl Strategy<Value = &'static str> {
    prop_oneof![3 => Just("a"), 1 => Just("b")]
}

fn of_store() -> impl Strategy<Value = Value> {
    let chat = || prop_oneof![4 => Just("s"), 1 => Just("t")];
    let count = prop_oneof![9 => Just(1), 1 => Just(60)];
    prop_oneof![
        3 => store().prop_map(|store| json!({"open_for": [store, 0]})),
        2 => store().prop_map(|store| json!({"close": store})),
        1 => (store(), chat()).prop_map(|(store, chat)| json!({"create": [store, chat]})),
        4 => (store(), chat(), select(vec!["one", "two"]), count)
            .prop_map(|(store, chat, text, count)| json!({"append": [store, chat, text, count]})),
        2 => (store(), chat()).prop_map(|(store, chat)| json!({"read": [store, chat]})),
        1 => store().prop_map(|store| json!({"retry_index": store})),
        1 => (store(), any::<bool>()).prop_map(|(store, smaller)| json!({"optimize": [store, smaller]})),
        1 => store().prop_map(|store| json!({"optimize_available": store})),
        1 => store().prop_map(|store| json!({"pragmas": [store, "journal_mode", "synchronous"]})),
    ]
}

/// What a command of Hermes does with the file.
fn of_program() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(json!({"repair": null})),
        Just(json!({"backup": null})),
        Just(json!({"health": null})),
        Just(json!({"config": "database: {journal_mode: delete}"})),
        Just(json!({"config": ""})),
    ]
}

/// What another program or a person can do with the file.
fn of_others() -> impl Strategy<Value = Value> {
    let file = select(vec![
        "state.db",
        "state.db-wal",
        "state.db-shm",
        "state.db-journal",
        "old.db",
        "old.db-wal",
    ]);
    let copies = vec![
        ("state.db", "old.db"),
        ("state.db-wal", "old.db-wal"),
        ("state.db-shm", "old.db-shm"),
    ];
    // Another name than for a copy: an open store can still have this file, and a copy writes into the old one.
    let away = [
        ("state.db", "moved.db"),
        ("state.db-wal", "moved.db-wal"),
        ("state.db-shm", "moved.db-shm"),
    ];
    let back = copies.iter().chain(&away).map(|(from, to)| (*to, *from));
    let moves: Vec<_> = away.into_iter().chain(back).collect();
    // Not all of the file, its log or the index of the log. What SQLite does with another content under an open store
    // depends on the length of the log, and a shorter index kills the program. A new file in their place is another matter,
    // and so is one wrong value in the header.
    let new_content = select(vec!["state.db-journal", "old.db", "old.db-wal"]);
    // Not `state_meta`: an open that fails there made other parts before, and their order is free.
    let table = select(vec!["sessions", "messages", "system_prompts"]);
    // The place of a value in the header of the file, or in that of the log.
    // Not place 18 of the file: a strange value there makes it read-only, and then the SQLite of this package, which is
    // newer than that of Hermes, also refuses to make a trigger that is there already.
    let place_in_file = prop_oneof![0..18, 19..100];
    let in_file = (place_in_file, any::<u8>())
        .prop_map(|(place, byte)| json!({"write_at": [FILE, place, format!("{byte:02x}")]}));
    // The salt and the checksum of the log are random, so a fixed byte can be there already in one of the two programs.
    let in_log = (0..32, 1..=u8::MAX).prop_map(
        |(place, bits)| json!({"flip_at": ["state.db-wal", place, format!("{bits:02x}")]}),
    );
    let change = prop_oneof![
        8 => select(CHANGES.to_vec()).prop_map(|change| json!({"sql": [FILE, change]})),
        4 => select(OLDER.to_vec()).prop_map(|change| json!({"sql": [FILE, change]})),
        3 => select(OLD_PARTS.to_vec()).prop_map(|part| json!({"old": [part]})),
        2 => file.prop_map(|file| json!({"remove": file})),
        2 => select(moves).prop_map(|(from, to)| json!({"rename": [from, to]})),
        1 => select(copies).prop_map(|(from, to)| json!({"copy": [from, to]})),
        1 => (new_content, select(vec!["", "no database"])).prop_map(|(file, text)| json!({"write": [file, text]})),
        2 => prop_oneof![in_file, in_log],
        1 => (table, select(vec!["first", "last"])).prop_map(|(table, page)| json!({"damage": [table, page]})),
    ];
    change.prop_map(|change| json!({"can_fail": change}))
}
