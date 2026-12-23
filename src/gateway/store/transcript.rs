//! The messages of the chats.

use rusqlite::{Connection, OptionalExtension, Row, Transaction};
use serde_json::{Map, Value};

use super::StoreError;
use crate::gateway::{
    ids::{RowId, SessionId, random_hex},
    python::json_dumps,
};

/// Marks a content that is JSON and not text, for example a text with a picture.
const JSON_CONTENT: &str = "\0json:";

/// Marks a message of the gateway that ends a turn without an answer. The model does not see it.
const FAILED_TURN: &str = "failed_turn";

/// Ends a turn that has no answer with a text of the gateway. `now` is in seconds from 1970.
pub(super) fn add_notice(
    change: &Transaction<'_>,
    chat: &SessionId,
    notice: &str,
    card: Option<&Value>,
    now: f64,
) -> Result<(), StoreError> {
    change
        .prepare_cached(
            "INSERT INTO messages (session_id, role, content, display_kind, display_metadata, timestamp,
                 message_uid)
             VALUES (?, 'assistant', ?, ?, ?, ?, ?)",
        )?
        .execute((
            chat,
            stored(notice)?,
            FAILED_TURN,
            card.map(json_dumps).transpose()?,
            now,
            random_hex(),
        ))?;
    change
        .prepare_cached("UPDATE sessions SET message_count = message_count + 1 WHERE id = ?")?
        .execute([chat])?;
    Ok(())
}

/// Says in the chat why the gateway ended a turn. `mark` is the highest message from before the turn.
pub(super) fn close_turn(
    change: &Transaction<'_>,
    chat: &SessionId,
    notice: &str,
    card: Option<&Value>,
    mark: Option<RowId>,
    now: f64,
) -> Result<(), StoreError> {
    let last = change
        .query_row(
            "SELECT id, role = 'assistant' AND display_kind IS ? FROM messages
             WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system')
             ORDER BY id DESC LIMIT 1",
            (FAILED_TURN, chat),
            |row| Ok((row.get::<_, RowId>(0)?, row.get::<_, bool>(1)?)),
        )
        .optional()?;
    // The agent can have ended the turn itself, with a text that knows less.
    if let Some((id, true)) = last
        && mark.is_some_and(|mark| id > mark)
    {
        change.execute(
            "UPDATE messages SET content = ?, display_metadata = ? WHERE id = ?",
            (stored(notice)?, card.map(json_dumps).transpose()?, id),
        )?;
        return Ok(());
    }
    add_notice(change, chat, notice, card, now)
}

/// The highest row of all chats. The rows of a turn that starts now are above it.
pub(super) fn highest_row(base: &Connection) -> rusqlite::Result<RowId> {
    base.query_row("SELECT COALESCE(MAX(id), 0) FROM messages", [], |row| {
        row.get(0)
    })
}

/// The last message that the model gets, if it asks for something and no answer came.
pub(super) fn open_end(
    base: &Connection,
    chat: &SessionId,
    after: Option<RowId>,
) -> rusqlite::Result<bool> {
    let last = base
        .query_row(
            "SELECT role, id, COALESCE(tool_calls, '') NOT IN ('', '[]') FROM messages
             WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system')
             ORDER BY id DESC LIMIT 1",
            [chat],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, RowId>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            },
        )
        .optional()?;
    Ok(last.is_some_and(|(role, id, has_calls)| match &*role {
        "user" => after.is_none_or(|after| id > after),
        "tool" => after.is_some_and(|after| id > after),
        "assistant" => has_calls && after.is_none_or(|after| id > after),
        _ => false,
    }))
}

/// The chat as a person sees it: also the messages that the model does not get any more.
pub(in crate::gateway) fn for_the_person(
    base: &Connection,
    chat: &SessionId,
) -> Result<Vec<Value>, StoreError> {
    let mut rows = base.prepare_cached(
        "SELECT * FROM messages WHERE session_id = ? AND (active = 1 OR compacted = 1) ORDER BY id",
    )?;
    let messages = rows.query_map([chat], |row| Ok(Value::Object(shown(row)?)))?;
    Ok(messages.collect::<Result<_, _>>()?)
}

/// A message with the names that Hermes uses. A field without a value is left out.
fn shown(row: &Row<'_>) -> rusqlite::Result<Map<String, Value>> {
    const FOR_EACH_ROLE: [&str; 6] = [
        "api_content",
        "display_kind",
        "message_uid",
        "tool_call_id",
        "tool_name",
        "effect_disposition",
    ];
    const FOR_ANSWERS: [&str; 3] = ["finish_reason", "reasoning", "reasoning_content"];
    const JSON_FOR_ANSWERS: [&str; 3] = [
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
    ];
    let role: String = row.get("role")?;
    let content = match row.get::<_, Option<String>>("content")? {
        None => Value::Null,
        Some(text) => match text.strip_prefix(JSON_CONTENT).map(serde_json::from_str) {
            Some(Ok(content)) => content,
            _ => text.into(),
        },
    };
    let mut message = Map::from_iter([
        ("content".to_owned(), content),
        ("_db_persisted".to_owned(), true.into()),
        ("row_id".to_owned(), row.get::<_, i64>("id")?.into()),
        (
            "timestamp".to_owned(),
            row.get::<_, f64>("timestamp")?.into(),
        ),
    ]);
    let is_answer = role == "assistant";
    message.insert("role".to_owned(), role.into());
    let mut add = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            message.insert(name.to_owned(), value);
        }
    };
    let text = |name: &str| -> rusqlite::Result<_> {
        let text = row.get::<_, Option<String>>(name)?;
        Ok(text.filter(|text| !text.is_empty()))
    };
    let json = |name: &str| -> rusqlite::Result<_> {
        Ok(text(name)?.and_then(|text| serde_json::from_str::<Value>(&text).ok()))
    };
    for name in FOR_EACH_ROLE {
        add(name, text(name)?.map(Value::from));
    }
    add("message_id", text("platform_message_id")?.map(Value::from));
    add(
        "display_metadata",
        json("display_metadata")?.filter(Value::is_object),
    );
    add("tool_calls", json("tool_calls")?);
    if row.get::<_, Option<bool>>("observed")? == Some(true) {
        add("observed", Some(true.into()));
    }
    if !row.get::<_, bool>("active")? {
        add("archived", Some(true.into()));
    }
    if is_answer {
        for name in FOR_ANSWERS {
            add(name, text(name)?.map(Value::from));
        }
        for name in JSON_FOR_ANSWERS {
            add(name, json(name)?);
        }
    }
    Ok(message)
}

/// The content as it stands in the file. A text that looks like JSON content is JSON in the file.
fn stored(content: &str) -> serde_json::Result<String> {
    if content.starts_with(JSON_CONTENT) {
        Ok(format!("{JSON_CONTENT}{}", json_dumps(&content)?))
    } else {
        Ok(content.to_owned())
    }
}
