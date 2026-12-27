//! Brings the rows of the new file into order: no row needs one that is lost, and no value stops a later command.

use rusqlite::{Connection, params_from_iter, types::Value as Cell};
use serde_json::{Value, json};

use crate::{
    hermes_format::cell_to_f64,
    schema::meta,
    search_index::{INDEX_VERSION, VERSION_KEY},
};

use super::{
    RecoveryError,
    tables::{self, GENERATED_KEYS, in_transaction},
};

/// Rows with a `session_id`.
const DEPENDENT: [&str; 4] = [
    "messages",
    "session_model_usage",
    "compression_locks",
    "telegram_dm_topic_bindings",
];
/// A list of tools can be a hash of a prompt. An older one is the list itself, and that is never this long.
pub(super) const LOST_TOOLS: &str = "length(tool_names) = 64 AND NOT EXISTS (SELECT 1 FROM system_prompts WHERE \
     system_prompts.hash = sessions.tool_names)";
pub(super) const LOST_PARENT: &str = "parent_session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions AS parent WHERE \
     parent.id = sessions.parent_session_id)";
pub(super) const LOST_PROMPT: &str = "system_prompt_hash IS NOT NULL AND NOT EXISTS (SELECT 1 FROM system_prompts WHERE \
     system_prompts.hash = sessions.system_prompt_hash)";
/// The messages without a chat: the chat, the first time and the number.
pub(super) const LOST_CHATS: &str = "SELECT m.session_id, MIN(m.timestamp), COUNT(*) FROM messages AS m WHERE m.session_id \
     IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = m.session_id) GROUP BY m.session_id";
/// The times that a program can show as a date.
const GOOD_TIME: &str = "BETWEEN 0.0 AND 4200000000.0";

/// What the work on lost rows did.
#[derive(Debug, Default)]
pub(super) struct Cleaned {
    /// Chats that only their messages prove.
    pub(super) made_chats: u64,
    pub(super) kept_messages: u64,
    pub(super) removed_messages: u64,
    /// References to lost rows, and rows without what they need.
    pub(super) lost_links: u64,
    pub(super) report: Value,
}

/// Messages without their chat stay: they get a new chat, because no other copy of them can exist.
pub(super) fn remove_orphans(conn: &Connection) -> Result<Cleaned, RecoveryError> {
    in_transaction(conn, || {
        let mut cleaned = Cleaned::default();
        make_missing_chats(conn, &mut cleaned)?;
        let parents = change(
            conn,
            "sessions",
            LOST_PARENT,
            "UPDATE sessions SET parent_session_id = NULL",
        )?;
        let prompts = change(
            conn,
            "sessions",
            LOST_PROMPT,
            "UPDATE sessions SET system_prompt_hash = NULL",
        )? + change(
            conn,
            "sessions",
            LOST_TOOLS,
            "UPDATE sessions SET tool_names = NULL",
        )?;
        let unused = change(
            conn,
            "system_prompts",
            "NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.system_prompt_hash = system_prompts.hash) AND NOT EXISTS \
             (SELECT 1 FROM sessions WHERE sessions.tool_names = system_prompts.hash)",
            "DELETE FROM system_prompts",
        )?;
        cleaned.lost_links = parents + prompts;
        let mut report = json!({
            "sessions_reconstructed": cleaned.made_chats,
            "messages_retained": cleaned.kept_messages,
            "sessions_parent_cleared": parents,
            "session_prompt_refs_cleared": prompts,
            "system_prompts_removed": unused,
        });
        for table in DEPENDENT {
            let mut removed = 0;
            if !tables::columns(conn, table)?.is_empty() {
                let lost = format!(
                    "NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = \"{table}\".session_id)"
                );
                removed = change(conn, table, &lost, &format!("DELETE FROM \"{table}\""))?;
            }
            if table == "messages" {
                cleaned.removed_messages = removed;
            }
            cleaned.lost_links += removed;
            report[format!("{table}_removed")] = json!(removed);
        }
        report["total_removed_or_relinked"] = json!(cleaned.lost_links);
        cleaned.report = report;
        Ok(cleaned)
    })
}

fn make_missing_chats(conn: &Connection, cleaned: &mut Cleaned) -> Result<(), RecoveryError> {
    let mut statement = conn.prepare(LOST_CHATS)?;
    let mut cursor = super::cursor::Cursor::new(&mut statement, [])?;
    let mut lost = Vec::new();
    while let Some(row) = cursor.next()? {
        let [chat, first, count] = row.try_into().unwrap_or([const { Cell::Null }; 3]);
        lost.push((chat, start_of(&first)?, number(&count)));
    }
    let mut titles = Titles::new("recovered");
    for (chat, start, count) in lost {
        let title = titles.next(conn)?;
        make_chat(conn, &chat, start, &title, count)?;
        cleaned.made_chats += 1;
        cleaned.kept_messages += count;
    }
    Ok(())
}

pub(super) fn make_chat(
    conn: &Connection,
    id: &Cell,
    start: f64,
    title: &str,
    messages: u64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO sessions (id, source, started_at, title, message_count) VALUES (?, 'recovered', ?, ?, ?)",
        (id, start, title, messages),
    )?;
    Ok(())
}

/// The time of the first message, for a chat that nobody can read.
pub(super) fn start_of(first: &Cell) -> Result<f64, RecoveryError> {
    if *first == Cell::Null {
        return Ok(0.0);
    }
    cell_to_f64(first.into()).ok_or_else(|| {
        RecoveryError::Source("could not convert the time of a message to float".to_owned())
    })
}

pub(super) fn number(cell: &Cell) -> u64 {
    match cell {
        Cell::Integer(number) => u64::try_from(*number).unwrap_or_default(),
        _ => 0,
    }
}

/// Titles for chats that are lost. Two chats never have the same title.
pub(super) struct Titles {
    label: &'static str,
    number: u64,
}

impl Titles {
    pub(super) fn new(label: &'static str) -> Self {
        Self { label, number: 0 }
    }

    pub(super) fn next(&mut self, conn: &Connection) -> rusqlite::Result<String> {
        loop {
            self.number += 1;
            let title = format!(
                "[{} {}] session metadata was unreadable",
                self.label, self.number
            );
            let is_used = conn
                .prepare_cached("SELECT 1 FROM sessions WHERE title = ? LIMIT 1")?
                .exists([&title])?;
            if !is_used {
                return Ok(title);
            }
        }
    }
}

/// Changes the rows that match, and counts them.
fn change(conn: &Connection, table: &str, which: &str, change: &str) -> rusqlite::Result<u64> {
    let count = conn.query_row(
        &format!("SELECT COUNT(*) FROM \"{table}\" WHERE {which}"),
        [],
        |row| row.get(0),
    )?;
    if count > 0 {
        conn.execute(&format!("{change} WHERE {which}"), [])?;
    }
    Ok(count)
}

/// Repairs the values that a check of the pages does not see, and says which search indexes the file has.
pub(super) fn finish(conn: &Connection) -> Result<Value, RecoveryError> {
    let settings = repair_settings(conn)?;
    let times = repair_times(conn)?;
    let indexes: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type='table' AND name IN ('messages_fts', 'messages_fts_trigram') ORDER \
             BY name",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut report = json!({
        "fts_tables": indexes,
        "finalized": indexes.len() == 2,
        "model_config_reset": settings,
        "timestamps_repaired": times,
    });
    if indexes.len() < 2 {
        report["error"] = json!("fresh destination is missing required FTS tables");
        return Ok(report);
    }
    let keys: Vec<_> = GENERATED_KEYS
        .iter()
        .filter(|key| key.starts_with("fts_"))
        .collect();
    let places = vec!["?"; keys.len()].join(", ");
    in_transaction(conn, || {
        conn.execute(
            &format!("DELETE FROM state_meta WHERE key IN ({places})"),
            params_from_iter(keys),
        )?;
        meta::set(conn, VERSION_KEY, INDEX_VERSION)
    })?;
    Ok(report)
}

/// The next start of the chat changes this JSON, and a text that is no JSON stops it.
fn repair_settings(conn: &Connection) -> rusqlite::Result<u64> {
    if !has_column(conn, "sessions", "model_config")? {
        return Ok(0);
    }
    in_transaction(conn, || {
        change(
            conn,
            "sessions",
            "model_config IS NOT NULL AND json_valid(model_config) = 0",
            "UPDATE sessions SET model_config = '{}'",
        )
    })
}

fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    Ok(tables::columns(conn, table)?
        .iter()
        .any(|name| name == column))
}

/// A damaged cell can still be a number, but no time. A message takes the time of the message before it, and the order
/// stays.
fn repair_times(conn: &Connection) -> rusqlite::Result<u64> {
    const NOW: &str = "CAST(strftime('%s', 'now') AS REAL)";
    let bad = |column: &str| format!("NOT ({column} {GOOD_TIME})");
    in_transaction(conn, || {
        let mut repaired = 0;
        if has_column(conn, "messages", "timestamp")? {
            let from_others = format!(
                "UPDATE messages SET timestamp = COALESCE((SELECT p.timestamp FROM messages p WHERE p.session_id = \
                 messages.session_id AND p.id < messages.id AND p.timestamp {GOOD_TIME} ORDER BY p.id DESC LIMIT 1), \
                 (SELECT n.timestamp FROM messages n WHERE n.session_id = messages.session_id AND n.id > messages.id AND \
                 n.timestamp {GOOD_TIME} ORDER BY n.id LIMIT 1), (SELECT s.started_at FROM sessions s WHERE s.id = \
                 messages.session_id AND s.started_at {GOOD_TIME}), {NOW})"
            );
            repaired += change(conn, "messages", &bad("timestamp"), &from_others)?;
        }
        if has_column(conn, "sessions", "started_at")? {
            let from_messages = format!(
                "UPDATE sessions SET started_at = COALESCE((SELECT MIN(m.timestamp) FROM messages m WHERE m.session_id = \
                 sessions.id AND m.timestamp {GOOD_TIME}), {NOW})"
            );
            repaired += change(conn, "sessions", &bad("started_at"), &from_messages)?;
        }
        for column in ["ended_at", "last_activity_at"] {
            if has_column(conn, "sessions", column)? {
                let empty = format!("UPDATE sessions SET {column} = NULL");
                repaired += change(conn, "sessions", &bad(column), &empty)?;
            }
        }
        Ok(repaired)
    })
}
