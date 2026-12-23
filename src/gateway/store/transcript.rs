//! The messages of the chats.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::StoreError;
use crate::gateway::{
    ids::{AdmissionId, RowId, SessionId, random_hex},
    llm::{Message, Role},
    python::json_dumps,
};

/// Marks a content that is JSON and not text, for example a text with a picture.
const JSON_CONTENT: &str = "\0json:";

/// A message for the file.
#[derive(Default)]
pub(in crate::gateway) struct NewRow<'a> {
    pub(in crate::gateway) content: &'a str,
    /// What the model gets, if it is not the content.
    pub(in crate::gateway) text_for_model: Option<&'a str>,
    pub(in crate::gateway) admission: Option<&'a AdmissionId>,
    pub(in crate::gateway) finish_reason: Option<&'a str>,
    pub(in crate::gateway) display_kind: Option<&'a str>,
    pub(in crate::gateway) display_metadata: Option<&'a Value>,
    /// Seconds from 1970.
    pub(in crate::gateway) timestamp: f64,
}

/// A message that is in the file.
#[derive(Clone)]
pub(in crate::gateway) struct SavedRow {
    pub(in crate::gateway) id: RowId,
    pub(in crate::gateway) uid: String,
    pub(in crate::gateway) timestamp: f64,
}

/// Adds a message to a chat.
pub(in crate::gateway) fn add(
    change: &Transaction<'_>,
    chat: &SessionId,
    role: Role,
    row: &NewRow<'_>,
) -> Result<SavedRow, StoreError> {
    let saved = change
        .prepare_cached(
            "INSERT INTO messages (session_id, role, content, api_content, platform_message_id,
                 finish_reason, display_kind, display_metadata, timestamp, message_uid)
             VALUES (:chat, :role, :content, :api_content, :admission, :finish_reason, :display_kind,
                 :display_metadata, :timestamp, :uid)
             RETURNING id, message_uid, timestamp",
        )?
        .query_row(
            named_params! {
                ":chat": chat, ":role": role.name(), ":content": stored(row.content)?,
                ":api_content": row.text_for_model, ":admission": row.admission,
                ":finish_reason": row.finish_reason, ":display_kind": row.display_kind,
                ":display_metadata": row.display_metadata.map(json_dumps).transpose()?,
                ":timestamp": row.timestamp, ":uid": random_hex(),
            },
            |row| {
                Ok(SavedRow {
                    id: row.get(0)?,
                    uid: row.get(1)?,
                    timestamp: row.get(2)?,
                })
            },
        )?;
    change
        .prepare_cached("UPDATE sessions SET message_count = message_count + 1 WHERE id = ?")?
        .execute([chat])?;
    Ok(saved)
}

/// What the file keeps about the sender of a question.
pub(in crate::gateway) fn origin(
    chat: &SessionId,
    admission: &AdmissionId,
    request: &impl serde::Serialize,
) -> serde_json::Result<Value> {
    let place = json!(["local", null, null, chat, null, admission]);
    let owner = Uuid::new_v5(&Uuid::NAMESPACE_URL, json_dumps(&place)?.as_bytes());
    Ok(json!({"gateway_input_owner": owner.to_string(), "submission_id": request}))
}

/// Puts more text after a message.
pub(in crate::gateway) fn append(
    change: &Transaction<'_>,
    row: RowId,
    more: &str,
) -> rusqlite::Result<()> {
    change.execute(
        "UPDATE messages SET content = content || ?1, api_content = api_content || ?1 WHERE id = ?2",
        (more, row),
    )?;
    Ok(())
}

/// Takes a question that the model refused out of the chat. The person still sees it.
pub(in crate::gateway) fn set_aside(
    change: &Transaction<'_>,
    chat: &SessionId,
    row: RowId,
    kind: &str,
    metadata: &Value,
) -> Result<(), StoreError> {
    change.execute(
        "UPDATE messages SET active = 0, compacted = 1, display_kind = ?1, display_metadata = ?2 WHERE id = ?3",
        (kind, json_dumps(metadata)?, row),
    )?;
    change.execute(
        "UPDATE sessions SET rewind_count = rewind_count + 1, message_count =
             (SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND active = 1) WHERE id = ?1",
        [chat],
    )?;
    Ok(())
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

/// The chat as the model gets it. Hermes removes the space around each message.
///
/// This port has no tools yet, so the steps with tools in a chat of Hermes are left out.
pub(in crate::gateway) fn for_the_model(
    base: &Connection,
    chat: &SessionId,
) -> Result<Vec<Message>, StoreError> {
    let mut rows = base.prepare_cached(
        "SELECT role, COALESCE(api_content, content, '') FROM messages
         WHERE session_id = ? AND active = 1 AND role IN ('user', 'assistant') ORDER BY id",
    )?;
    let messages = rows.query_map([chat], |row| {
        let role = match row.get_ref(0)?.as_str()? {
            "user" => Role::User,
            _ => Role::Assistant,
        };
        Ok(Message::new(role, plain(row.get_ref(1)?.as_str()?).trim()))
    })?;
    Ok(messages.collect::<Result<_, _>>()?)
}

/// The number of messages that the model gets.
pub(in crate::gateway) fn count(base: &Connection, chat: &SessionId) -> rusqlite::Result<u32> {
    base.query_row(
        "SELECT COUNT(*) FROM messages WHERE session_id = ? AND active = 1",
        [chat],
        |row| row.get(0),
    )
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

/// The text of a content from the file. Pictures and other parts are left out.
fn plain(content: &str) -> String {
    let json = content.strip_prefix(JSON_CONTENT).map(serde_json::from_str);
    match json {
        Some(Ok(Value::String(text))) => text,
        Some(Ok(Value::Array(parts))) => {
            let texts = parts.iter().filter_map(|part| part["text"].as_str());
            Vec::from_iter(texts).join("\n")
        }
        _ => content.to_owned(),
    }
}
