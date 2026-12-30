//! Chats that a refused message still blocks.
//!
//! A provider can refuse a message because of its safety rules, and it always looks at the whole chat. So each later
//! message gets the same answer. Hermes now takes a refused turn away from the model at once, but an older one kept it.
//! The first opens of such a file repair these chats: the refused turns go away from the model, and the messages of the
//! person stay on the screen with a note.
//!
//! The rules and the log lines are those of `legacy_refusal.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use ferrmes_types::{Json, JsonError, JsonObject, Wtf8};
use indexmap::IndexMap;
use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params_from_iter,
    types::Value,
};
use serde_json::json;
use tracing::{info, warn};

use crate::{
    StoreError,
    columns::is_truthy,
    hermes_format::{LOG, cell_to_int, for_sqlite, json, utf8_error},
    messages::{author, read},
    schema::{marks, meta},
    sessions::leases::{earlier_parts, is_busy},
    store::open::TIME_FOR_OLD_ROWS,
};

/// In `state_meta`: the repair is complete.
pub(crate) const DONE: &str = "legacy_refusal_repair";
/// The last chat that the search looked at, and whether it looked at all chats.
const CURSOR: &str = "legacy_refusal_repair_session_cursor";
const SCANNED: &str = "legacy_refusal_repair_scanned";
/// The chats that still wait for the repair.
const PENDING: &str = "legacy_refusal_repair_pending";

/// The name of the refusal in the message about the failed turn, and the kind of that message.
const REFUSED: &str = "content_policy_blocked";
const FAILED_TURN: &str = "failed_turn";
/// The kind of the message of the person, and the note that the screen shows with it.
const SHOWN_AS: &str = "content_refused";
const NOTICE: &str =
    "This message was refused by the model's safety filter — try a different query.";

/// Goes on with the repair. A problem here must not stop the open, so the next open tries again.
pub(crate) fn repair(conn: &Connection) {
    if let Err(error) = go_on(conn, TIME_FOR_OLD_ROWS) {
        let reason = match error {
            StoreError::Json(error) => error.to_string(),
            error => error.log_message(),
        };
        warn!(
            target: LOG,
            "Legacy safety-refusal repair skipped this open; it retries on the next one\n{reason}",
        );
    }
}

enum Outcome {
    Repaired,
    Skipped,
    /// A program works on the chat now.
    Deferred,
}

/// If the time is over, the other chats wait. One chat is always possible.
fn go_on(conn: &Connection, time: Duration) -> Result<(), StoreError> {
    if meta::value(conn, DONE)?.is_some() {
        return Ok(());
    }
    let end = Instant::now() + time;
    let mut cursor = read_cursor(conn)?;
    let mut is_scanned = meta::value(conn, SCANNED)?.is_some();
    let mut found = Vec::new();
    if !is_scanned {
        is_scanned = find(conn, &mut cursor, &mut found, end)?;
    }
    let queue = unique(
        pending(conn)?
            .into_iter()
            .chain(found.iter().map(|chat| Json::from(chat.as_str()))),
    );

    let (mut repaired, mut skipped, mut deferred) = (0, 0, 0);
    let mut handled = HashSet::new();
    let mut kept = IndexMap::new();
    for (place, (key, chat)) in queue.into_iter().enumerate() {
        if place > 0 && Instant::now() >= end {
            kept.insert(key, chat);
            continue;
        }
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        let outcome = match chat_id(&tx, &chat)? {
            Some(chat) => repair_chat(&tx, &chat)?,
            None => Outcome::Skipped,
        };
        tx.commit()?;
        match outcome {
            Outcome::Repaired => repaired += 1,
            Outcome::Skipped => skipped += 1,
            Outcome::Deferred => {
                deferred += 1;
                kept.insert(key, chat);
                continue;
            }
        }
        handled.insert(key);
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    save_progress(&tx, &cursor, is_scanned, &handled, kept)?;
    tx.commit()?;
    if repaired > 0 || deferred > 0 {
        info!(
            target: LOG,
            "Legacy safety-refusal repair: {repaired} chat(s) unlocked, {skipped} left as-is, {deferred} deferred (busy)",
        );
    }
    Ok(())
}

/// Another program can do the same repair at this time, so this adds to its notes.
fn save_progress(
    tx: &Transaction<'_>,
    cursor: &Value,
    is_scanned: bool,
    handled: &HashSet<String>,
    kept: IndexMap<String, Json>,
) -> Result<(), StoreError> {
    if meta::value(tx, DONE)?.is_some() {
        return Ok(());
    }
    let mut waiting = unique(pending(tx)?);
    waiting.retain(|key, _| !handled.contains(key) && !kept.contains_key(key));
    waiting.extend(kept);
    let is_scanned = is_scanned || meta::value(tx, SCANNED)?.is_some();
    if is_scanned && waiting.is_empty() {
        meta::set(tx, DONE, "1")?;
        for key in [CURSOR, SCANNED, PENDING] {
            meta::delete(tx, key)?;
        }
        return Ok(());
    }
    let other = read_cursor(tx)?;
    match (cursor, &other) {
        (Value::Text(cursor), Value::Text(other)) => meta::set(tx, CURSOR, cursor.max(other))?,
        (Value::Blob(cursor), Value::Blob(other)) => {
            tx.execute(
                "INSERT OR REPLACE INTO state_meta (key, value) VALUES (?, ?)",
                (CURSOR, cursor.max(other)),
            )?;
        }
        (left, right) => {
            let kind = |value: &Value| match value {
                Value::Text(_) => "str",
                Value::Blob(_) => "bytes",
                Value::Real(_) => "float",
                Value::Integer(_) => "int",
                Value::Null => "NoneType",
            };
            return Err(StoreError::WrongType(format!(
                "'>' not supported between instances of '{}' and '{}'",
                kind(right),
                kind(left)
            )));
        }
    }
    if is_scanned {
        meta::set(tx, SCANNED, "1")?;
    }
    meta::set(tx, PENDING, waiting.values().collect::<Json>().as_str())?;
    Ok(())
}

fn pending(conn: &Connection) -> Result<Vec<Json>, StoreError> {
    let Some(list) = meta::value(conn, PENDING)?.filter(|list| is_truthy(list.into())) else {
        return Ok(Vec::new());
    };
    // Bytes with a zero are UTF-16 or UTF-32.
    if let Value::Blob(bytes) = &list
        && !bytes.contains(&0)
        && let Err(error) = str::from_utf8(bytes)
    {
        return Err(StoreError::WrongType(utf8_error(bytes, error)));
    }
    let list = json::from_cell((&list).into())?;
    if let Some(chats) = list.to_items() {
        let kind = chats.iter().find_map(Json::unhashable);
        if let Some(kind) = kind {
            let error = format!("cannot use '{kind}' as a dict key (unhashable type: '{kind}')");
            return Err(StoreError::WrongType(error));
        }
        return Ok(chats);
    }
    // Damage can leave another value. As a list, Python takes the names of an object and the characters of a text.
    if let Some(chats) = list.to_object() {
        return Ok(chats.iter().map(|(chat, _)| chat.into()).collect());
    }
    if let Some(chats) = list.to_text() {
        let mut character = [0; 4];
        let characters = to_string(&chats)?;
        return Ok(characters
            .chars()
            .map(|ch| Json::from(&*ch.encode_utf8(&mut character)))
            .collect());
    }
    let kind = match list.as_str() {
        "null" => "NoneType",
        "true" | "false" => "bool",
        _ if list.to_f64().is_some() => "float",
        _ => "int",
    };
    let error = format!("Value after * must be an iterable, not {kind}");
    Err(StoreError::WrongType(error))
}

fn read_cursor(conn: &Connection) -> rusqlite::Result<Value> {
    Ok(meta::value(conn, CURSOR)?
        .filter(|value| is_truthy(value.into()))
        .unwrap_or_else(|| Value::Text(String::new())))
}

fn unique(chats: impl IntoIterator<Item = Json>) -> IndexMap<String, Json> {
    let mut queue = IndexMap::new();
    for chat in chats {
        // Python's dict keeps the type of the first key, even when an int, bool and float compare equal.
        let key = match chat.as_str() {
            "false" | "-0" => "0".to_owned(),
            "true" => "1".to_owned(),
            key => match chat.to_f64() {
                Some(0.0) => "0".to_owned(),
                // A float may print a shorter decimal than the exact integer Python compares it with.
                Some(value) if value.is_finite() && value.fract() == 0.0 => format!("{value:.0}"),
                Some(value) => value.to_string(),
                None => key.to_owned(),
            },
        };
        queue.entry(key).or_insert(chat);
    }
    queue
}

/// SQLite applies the TEXT affinity of `sessions.id` to the bound number.
fn chat_id(tx: &Transaction<'_>, chat: &Json) -> Result<Option<String>, StoreError> {
    if let Some(text) = chat.to_text() {
        return to_string(&text).map(Some);
    }
    let value = match chat.as_str() {
        "null" => return Ok(None),
        "false" => Value::Integer(0),
        "true" => Value::Integer(1),
        text => match chat.to_f64() {
            Some(real) => Value::Real(real),
            None => Value::Integer(text.parse().map_err(|_| StoreError::TooLarge)?),
        },
    };
    Ok(tx
        .prepare_cached("SELECT CAST(? AS TEXT)")?
        .query_row([value], |row| row.get(0))?)
}

fn to_string(chat: &Wtf8) -> Result<String, StoreError> {
    let chat = chat.as_str().map_err(|_| StoreError::HalfCharacter)?;
    Ok(chat.to_owned())
}

/// Looks for chats whose last turn was refused, in the order of their ids. Nobody goes on in the chat of a helper or of a
/// job, so these stay. Returns whether it looked at all chats.
fn find(
    conn: &Connection,
    cursor: &mut Value,
    found: &mut Vec<String>,
    end: Instant,
) -> rusqlite::Result<bool> {
    const CHATS: usize = 250;
    // With the index, this reads only the last messages of each chat.
    let mut query = conn.prepare(&format!(
        "SELECT s.id, (SELECT CASE WHEN m.display_kind = '{FAILED_TURN}' THEN COALESCE(m.display_metadata, '') END
             FROM messages m INDEXED BY idx_messages_session_id
             WHERE m.session_id = s.id AND m.active = 1 AND m.role = 'assistant' AND (m.display_kind = '{FAILED_TURN}'
                 OR (COALESCE(m.display_kind, '') = '' AND COALESCE(m.tool_calls, '') IN ('', '[]')))
             ORDER BY m.id DESC LIMIT 1)
         FROM sessions s
         WHERE s.id > ? AND s.source NOT IN ('subagent', 'cron', 'batch', 'kanban', 'curator', 'tool')
             AND {} IS NULL AND NOT {}
         ORDER BY s.id LIMIT {CHATS}",
        marks::mark("s", marks::DELEGATE_FROM),
        marks::is_helper("s"),
    ))?;
    loop {
        let chats = query
            .query_map([&*cursor], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
        let is_end = chats.len() < CHATS;
        if let Some((last, _)) = chats.last() {
            *cursor = Value::Text(last.clone());
        }
        let refused = chats
            .into_iter()
            .filter(|(_, failure)| failure.as_ref().is_some_and(|text| text.contains(REFUSED)));
        found.extend(refused.map(|(chat, _)| chat));
        if is_end || Instant::now() >= end {
            return Ok(is_end);
        }
    }
}

/// The values of a message that show how a turn started or ended.
struct Message {
    /// A text in a file from an even older form.
    id: Value,
    role: String,
    content: Value,
    tool_calls: Value,
    display_kind: Option<String>,
    display_metadata: Value,
    has_summary: bool,
}

impl Message {
    const COLUMNS: &str =
        "id, role, content, tool_calls, display_kind, display_metadata, _compressed_summary";

    fn new(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            role: row.get(1)?,
            content: row.get(2)?,
            tool_calls: row.get(3)?,
            display_kind: row.get(4)?,
            display_metadata: row.get(5)?,
            has_summary: is_truthy(row.get_ref(6)?),
        })
    }

    fn is_failure(&self) -> bool {
        self.display_kind.as_deref() == Some(FAILED_TURN)
    }

    fn is_refusal(&self) -> Result<bool, JsonError> {
        if self.role != "assistant" || !self.is_failure() {
            return Ok(false);
        }
        let metadata = decode_metadata(&self.display_metadata)?;
        let code = metadata
            .get("error_surface")
            .and_then(|error| error.get("code")?.to_text());
        Ok(code.is_some_and(|code| code.as_str() == Ok(REFUSED)))
    }

    /// Whether the model answered here, without a call of a tool.
    fn is_answer(&self) -> bool {
        let has_calls = match &self.tool_calls {
            Value::Null => false,
            Value::Text(calls) => !matches!(calls.as_str(), "" | "[]"),
            _ => true,
        };
        let has_kind = self
            .display_kind
            .as_ref()
            .is_some_and(|kind| !kind.is_empty());
        self.role == "assistant" && !has_kind && !has_calls
    }
}

fn decode_metadata(cell: &Value) -> Result<JsonObject, JsonError> {
    let mut warnings = Vec::new();
    let metadata = read::metadata(cell.into(), &mut warnings);
    log(&warnings);
    Ok(metadata?.unwrap_or_default())
}

fn log(warnings: &[&str]) {
    for warning in warnings {
        warn!(target: LOG, "{warning}");
    }
}

fn select(conn: &Connection, chat: &str, condition: &str) -> rusqlite::Result<Vec<Message>> {
    conn.prepare_cached(&format!(
        "SELECT {} FROM messages WHERE session_id = ? AND {condition} ORDER BY id",
        Message::COLUMNS,
    ))?
    .query_map([chat], Message::new)?
    .collect()
}

/// The program that repairs another chat can have changed this one, so this reads it again.
fn repair_chat(tx: &Transaction<'_>, chat: &str) -> Result<Outcome, StoreError> {
    let end_reason: Option<Option<String>> = tx
        .prepare_cached("SELECT end_reason FROM sessions WHERE id = ?")?
        .query_row([chat], |row| row.get(0))
        .optional()?;
    let is_open = end_reason.is_some_and(|reason| reason.as_deref() != Some("compression"));
    if !is_open || has_refusal_in_summary(tx, chat)? {
        return Ok(Outcome::Skipped);
    }
    let messages = select(
        tx,
        chat,
        "active = 1 AND role NOT IN ('session_meta', 'system')",
    )?;
    let turns = refused_turns(&messages)?;
    if turns.is_empty() {
        return Ok(Outcome::Skipped);
    }
    if is_busy(tx, chat)? {
        return Ok(Outcome::Deferred);
    }
    for turn in turns {
        let ids = turn.ids.iter().map(|id| for_sqlite(*id));
        let ids = ids.collect::<Result<Vec<_>, _>>()?;
        tx.execute(
            &format!(
                "UPDATE messages SET active = 0 WHERE id IN ({})",
                vec!["?"; ids.len()].join(","),
            ),
            params_from_iter(&ids),
        )?;
        if let Some(id) = turn.shown {
            // The id is a text in a file from an even older form. As a number, it can be the id of no message.
            let id = for_sqlite(id)?;
            let metadata = tx
                .prepare_cached("SELECT display_metadata FROM messages WHERE id = ?")?
                .query_row([id], |row| row.get(0))
                .optional()?;
            let metadata = metadata.ok_or_else(|| {
                StoreError::WrongType("'NoneType' object is not subscriptable".to_owned())
            })?;
            let mut metadata = decode_metadata(&metadata)?;
            metadata.insert(SHOWN_AS, json!({"notice": NOTICE}).into());
            tx.prepare_cached(
                "UPDATE messages SET compacted = 1, display_kind = ?, display_metadata = ? WHERE id = ?",
            )?
            .execute((SHOWN_AS, Json::from(&metadata).as_str(), id))?;
        }
    }
    count_again(tx, chat)?;
    Ok(Outcome::Repaired)
}

/// Whether a summary of the chat can have the refused text. The model sees it there, so the repair cannot help.
fn has_refusal_in_summary(conn: &Connection, chat: &str) -> Result<bool, StoreError> {
    let failed = format!("display_kind = '{FAILED_TURN}'");
    let has_refusal = |part: &str, condition: &str| {
        for message in select(conn, part, condition)? {
            if message.is_refusal()? {
                return Ok::<_, StoreError>(true);
            }
        }
        Ok(false)
    };
    if has_refusal(chat, &format!("active = 0 AND {failed}"))? {
        return Ok(true);
    }
    for part in earlier_parts(conn, chat)? {
        if has_refusal(&part, &failed)? {
            return Ok(true);
        }
    }
    Ok(false)
}

struct Turn {
    ids: Vec<i128>,
    /// The message of a person. Nobody sees a message that Hermes itself wrote.
    shown: Option<i128>,
}

/// The refused turns at the end of the chat, if they block it.
fn refused_turns(messages: &[Message]) -> Result<Vec<Turn>, StoreError> {
    let end = messages
        .iter()
        .rposition(|message| message.is_failure() || message.is_answer());
    let Some(end) = end else {
        return Ok(Vec::new());
    };
    if !messages[end].is_refusal()? {
        return Ok(Vec::new());
    }
    let answer = messages[..end].iter().rposition(Message::is_answer);
    if answer.is_none() && messages[..end].iter().any(|message| message.role == "tool") {
        // This was one task, and not a chat. Without these messages, nothing of it stays.
        return Ok(Vec::new());
    }
    let start = answer.map_or(0, |place| place + 1);
    let turns: Vec<_> = messages[start..=end]
        .split_inclusive(Message::is_failure)
        .collect();
    let mut refused = Vec::new();
    for messages in turns {
        if !messages.last().map_or(Ok(false), Message::is_refusal)? {
            if refused.is_empty() {
                continue;
            }
            // Another failure is between the refusals.
            return Ok(Vec::new());
        }
        refused.push(messages);
    }
    refused
        .into_iter()
        .map(turn)
        .collect::<Result<Option<_>, _>>()
        .map(Option::unwrap_or_default)
}

/// A turn that starts with the message of a user. `None` if it does not, or if this message has a summary too.
fn turn(messages: &[Message]) -> Result<Option<Turn>, StoreError> {
    let Some(first) = messages.first() else {
        return Ok(None);
    };
    if first.role != "user" || first.has_summary {
        return Ok(None);
    }
    let decode = || {
        let mut warnings = Vec::new();
        let content = read::content((&first.content).into(), &mut warnings);
        log(&warnings);
        content
    };
    if author::is_summary(&decode()?) {
        return Ok(None);
    }
    // Hermes reads the values again here, and its log has the lines about damaged ones again.
    let content = decode()?;
    decode_metadata(&first.display_metadata)?;
    let is_from_person = author::is_from_person(&content, first.display_kind.as_deref())?;
    let ids = messages
        .iter()
        .map(|message| cell_to_int((&message.id).into()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(Turn {
        shown: ids.first().copied().filter(|_| is_from_person),
        ids,
    }))
}

/// Writes the number of the messages and of the tool calls. A screen that shows the chat sees the higher number of
/// changes, and reads the chat again.
pub(crate) fn count_again(tx: &Transaction<'_>, chat: &str) -> Result<(), StoreError> {
    let calls = tx
        .prepare_cached("SELECT tool_calls FROM messages WHERE session_id = ? AND active = 1")?
        .query_map([chat], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    let mut number = 0;
    for cell in &calls {
        number += match cell {
            Value::Text(_) => match json::or_warn(json::from_cell(cell.into()), || {})? {
                Some(calls) => match calls.to_items() {
                    Some(calls) => calls.len(),
                    None => json::is_truthy(&calls).into(),
                },
                None => 0,
            },
            cell => is_truthy(cell.into()).into(),
        };
    }
    tx.prepare_cached(
        "UPDATE sessions SET message_count = ?, tool_call_count = ?, rewind_count = COALESCE(rewind_count, 0) + 1
         WHERE id = ?",
    )?
    .execute((calls.len(), number, chat))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Store, StoreOptions};

    use super::*;

    #[test]
    fn pending_repair_ids_keep_the_first_python_numeric_key() -> Result<(), JsonError> {
        // META-001: dict.fromkeys in legacy_refusal.py preserves the first spelling of each key.
        for (pending, expected) in [
            ("[-0.0, false, 0]", &["-0.0"][..]),
            (
                "[1000000000000000100, 1000000000000000100.0]",
                &["1000000000000000100", "1.0000000000000001e+18"][..],
            ),
        ] {
            let pending = Json::parse(pending)?;
            let queue = unique(pending.to_items().unwrap_or_default());
            assert_eq!(
                queue.values().map(Json::as_str).collect::<Vec<_>>(),
                expected
            );
        }
        Ok(())
    }

    /// The other program looked at more chats, and one of its chats waits.
    #[test]
    fn the_notes_of_another_program_stay() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        drop(Store::open(&path, StoreOptions::default())?);
        let mut conn = Connection::open(&path)?;
        meta::delete(&conn, DONE)?;
        meta::set(&conn, CURSOR, "m")?;
        meta::set(&conn, PENDING, r#"["busy", "done", "other"]"#)?;
        let handled = HashSet::from([Json::from("done").to_string()]);
        let kept = || unique([Json::from("busy")]);
        for (cursor, is_scanned, expected) in
            [("k", false, "m"), ("n", true, "n"), ("a", false, "n")]
        {
            let tx = conn.transaction()?;
            save_progress(
                &tx,
                &Value::Text(cursor.to_owned()),
                is_scanned,
                &handled,
                kept(),
            )?;
            tx.commit()?;
            let note = |key| meta::get(&conn, key);
            assert_eq!(note(CURSOR)?.as_deref(), Some(expected));
            assert_eq!(note(PENDING)?.as_deref(), Some(r#"["other", "busy"]"#));
            assert_eq!(note(SCANNED)?.is_some(), expected == "n");
            assert!(note(DONE)?.is_none());
        }
        // Somebody else can also end the repair.
        meta::set(&conn, DONE, "1")?;
        let tx = conn.transaction()?;
        save_progress(&tx, &Value::Text("z".to_owned()), true, &handled, kept())?;
        assert_eq!(meta::get(&tx, CURSOR)?.as_deref(), Some("n"));
        Ok(())
    }

    /// As in Hermes, an open without time looks at one part of the chats and repairs one of them.
    #[test]
    fn a_repair_without_time_goes_on_at_the_next_open() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        drop(Store::open(&path, StoreOptions::default())?);
        let conn = Connection::open(&path)?;
        // The search reads 250 chats at a time.
        conn.execute_batch(
            "DELETE FROM state_meta WHERE key = 'legacy_refusal_repair';
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 260)
             INSERT INTO sessions (id, source, started_at) SELECT printf('%03d', i), 'cli', 1 FROM n;
             INSERT INTO messages (session_id, role, content, timestamp)
             SELECT id, 'user', 'question', 1 FROM sessions WHERE id IN ('001', '002', '003', '255');
             INSERT INTO messages (session_id, role, content, timestamp, display_kind, display_metadata)
             SELECT session_id, 'assistant', 'refused', 2, 'failed_turn',
                 '{\"error_surface\": {\"code\": \"content_policy_blocked\"}}' FROM messages",
        )?;
        let blocked = || -> rusqlite::Result<Vec<String>> {
            conn.prepare(
                "SELECT DISTINCT session_id FROM messages WHERE active = 1 ORDER BY session_id",
            )?
            .query_map([], |row| row.get(0))?
            .collect()
        };
        for (expected, cursor, waiting) in [
            (&["002", "003", "255"][..], "250", r#"["002", "003"]"#),
            (&["003", "255"], "260", r#"["003", "255"]"#),
            (&["255"], "260", r#"["255"]"#),
        ] {
            go_on(&conn, Duration::ZERO)?;
            assert_eq!(blocked()?, expected);
            assert_eq!(meta::get(&conn, CURSOR)?.as_deref(), Some(cursor));
            assert_eq!(meta::get(&conn, PENDING)?.as_deref(), Some(waiting));
            assert_eq!(meta::has(&conn, SCANNED)?, cursor == "260");
            assert!(!meta::has(&conn, DONE)?);
        }
        go_on(&conn, Duration::ZERO)?;
        assert!(blocked()?.is_empty() && meta::has(&conn, DONE)?);
        Ok(())
    }
}
