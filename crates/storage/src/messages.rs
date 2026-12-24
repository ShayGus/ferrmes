//! The messages of a chat.

use std::borrow::Cow;

use rusqlite::{
    Row, ToSql, Transaction, ffi, named_params,
    types::{Assign, FromSql, FromSqlResult, Value as Cell, ValueRef},
};
use serde_json::{Map, Value};
use tracing::warn;

use crate::{
    Role, SessionId, Store, StoreError,
    checkpoints::{last_with_checkpoint, remove_older},
    identity::display_identity,
    names::random_name,
    python,
    sessions::stored_object,
    store::cell,
    time,
    tool_calls::{OpenCalls, ToolCallUids, complete, name_calls},
};

/// Marks a content that is JSON and not text, for example a text with a picture.
const JSON: &str = "\0json:";
/// The name in the display data of a message for what the message says about the use of data.
const DATA_USE: &str = "data_use";
/// The least time between two messages of a group that come without a time.
const STEP: f64 = 1e-6;

/// The number of a message in the file. A later message has a higher number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(i64);

impl RowId {
    #[must_use]
    pub fn get(self) -> i64 {
        self.0
    }
}

impl ToSql for RowId {
    fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
        self.0.to_sql(to)
    }
}

impl FromSql for RowId {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        i64::column_result(value).map(Self)
    }
}

/// A message to save.
///
/// The fields after `data_use` count only in a group of messages, see [`Store::append_batch`].
#[derive(Clone, Debug, PartialEq)]
pub struct NewMessage {
    pub role: Role,
    /// A text, a list of parts, or nothing. A number is stored as text.
    pub content: Value,
    /// Seconds since the start of 1970. A message without a time, or with one that makes no sense, gets the time of
    /// the write.
    pub timestamp: Option<f64>,
    /// The tools that the model wants to use.
    pub tool_calls: Vec<Value>,
    /// The call that a tool result answers, and the name of the tool.
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    /// What is known about the effect of a tool that did not end normally.
    pub effect_disposition: Option<String>,
    pub token_count: Option<i64>,
    pub finish_reason: Option<String>,
    /// The thinking of the model, in the forms of the different providers. A text stays as it is, and another value
    /// is stored as JSON.
    pub reasoning: Option<String>,
    pub reasoning_content: Option<String>,
    pub reasoning_details: Option<Value>,
    pub codex_reasoning_items: Option<Value>,
    pub codex_message_items: Option<Value>,
    /// The name of the message in its chat app.
    pub platform_message_id: Option<String>,
    /// The bot only saw the message in a group. Nobody sent it to the bot.
    pub observed: bool,
    /// The message is the summary of a chat that Hermes made shorter.
    pub compressed_summary: bool,
    /// The text that the model got, if it is not the content.
    pub api_content: Option<String>,
    /// How to show the message to a person.
    pub display_kind: Option<String>,
    pub display_metadata: Map<String, Value>,
    /// The fixed name of the message. A message without one gets a new one.
    pub message_uid: Option<String>,
    pub data_use: Vec<String>,
    /// The fixed names of the messages that Hermes joined into this one.
    pub absorbed_message_uids: Vec<String>,
    /// The fixed names of the tool calls. A call without one gets a new one.
    pub tool_call_uids: ToolCallUids,
    /// The fixed name of the call that a tool result answers. Without one, the store looks for the call in the group.
    pub tool_call_uid: Option<String>,
}

impl NewMessage {
    /// A message with only a role and a content.
    #[must_use]
    pub fn new(role: Role, content: impl Into<Value>) -> Self {
        Self {
            role,
            content: content.into(),
            timestamp: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            effect_disposition: None,
            token_count: None,
            finish_reason: None,
            reasoning: None,
            reasoning_content: None,
            reasoning_details: None,
            codex_reasoning_items: None,
            codex_message_items: None,
            platform_message_id: None,
            observed: false,
            compressed_summary: false,
            api_content: None,
            display_kind: None,
            display_metadata: Map::new(),
            message_uid: None,
            data_use: Vec::new(),
            absorbed_message_uids: Vec::new(),
            tool_call_uids: ToolCallUids::new(),
            tool_call_uid: None,
        }
    }
}

/// What the store gave to a message of a group.
#[derive(Clone, Debug, PartialEq)]
pub struct Appended {
    pub id: RowId,
    pub timestamp: f64,
    pub message_uid: String,
    pub tool_call_uids: ToolCallUids,
    pub tool_call_uid: Option<String>,
}

/// A message as it is in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: RowId,
    pub role: Role,
    pub content: Value,
    pub timestamp: f64,
    pub tool_call_id: Option<String>,
    /// Empty if the stored text is damaged.
    pub tool_calls: Vec<Value>,
    pub tool_name: Option<String>,
    pub effect_disposition: Option<String>,
    pub token_count: Option<i64>,
    pub finish_reason: Option<String>,
    pub reasoning: Option<String>,
    pub reasoning_content: Option<String>,
    /// These three come back as the stored text.
    pub reasoning_details: Option<String>,
    pub codex_reasoning_items: Option<String>,
    pub codex_message_items: Option<String>,
    pub platform_message_id: Option<String>,
    pub observed: bool,
    pub compressed_summary: bool,
    pub api_content: Option<String>,
    pub display_kind: Option<String>,
    /// Empty if the stored text is damaged.
    pub display_metadata: Map<String, Value>,
    pub message_uid: Option<String>,
    /// These two come back as the stored text.
    pub absorbed_message_uids: Option<String>,
    pub tool_call_uids: Option<String>,
    pub tool_call_uid: Option<String>,
}

impl Store {
    /// Saves one message at the end of a chat.
    ///
    /// As in Hermes, it differs from a group of one message: it keeps the thinking for each role, and it does not
    /// store `data_use`, `absorbed_message_uids`, `tool_call_uids` and `tool_call_uid`.
    ///
    /// # Errors
    ///
    /// If the chat is missing, if it ended because Hermes made it shorter, or if the file does not work.
    pub fn append(&mut self, chat: &SessionId, message: NewMessage) -> Result<RowId, StoreError> {
        let message = NewMessage {
            data_use: Vec::new(),
            absorbed_message_uids: Vec::new(),
            tool_call_uids: ToolCallUids::new(),
            tool_call_uid: None,
            ..message
        };
        self.write(|change| {
            check_open(change, chat)?;
            let names = Names::new(&message, &mut OpenCalls::default());
            let timestamp = stored_time(message.timestamp, time::now());
            let row = insert(change, chat, &message, &names, timestamp, true)?;
            count(change, chat, 1, message.tool_calls.len())?;
            Ok(row)
        })
    }

    /// Saves a group of messages at the end of a chat: all of them, or none. An empty group changes nothing, also if
    /// the chat is missing.
    ///
    /// # Errors
    ///
    /// If the chat is missing, if it ended because Hermes made it shorter, or if the file does not work.
    pub fn append_batch(
        &mut self,
        chat: &SessionId,
        messages: &[NewMessage],
    ) -> Result<Vec<Appended>, StoreError> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        self.write(|change| {
            check_open(change, chat)?;
            let mut now = time::now();
            let mut calls = OpenCalls::default();
            let mut done = Vec::with_capacity(messages.len());
            for message in messages {
                let names = Names::new(message, &mut calls);
                let timestamp = stored_time(message.timestamp, now);
                let keeps_reasoning = message.role == Role::ASSISTANT;
                let id = insert(change, chat, message, &names, timestamp, keeps_reasoning)?;
                now = now.max(timestamp) + STEP;
                done.push(Appended {
                    id,
                    timestamp,
                    message_uid: names.message,
                    tool_call_uids: names.calls,
                    tool_call_uid: names.answered_call,
                });
            }
            if let Some(newest) = last_with_checkpoint(messages) {
                remove_older(change, chat, done[newest].id)?;
            }
            let calls = messages
                .iter()
                .map(|message| message.tool_calls.len())
                .sum();
            count(change, chat, messages.len(), calls)?;
            Ok(done)
        })
    }

    /// Reads the messages that the model sees, in order. A chat without messages and an unknown chat give an empty
    /// list.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn messages(&self, chat: &SessionId) -> Result<Vec<Message>, StoreError> {
        let mut messages = self.base.prepare_cached(
            "SELECT * FROM messages WHERE session_id = ? AND active = 1 ORDER BY id",
        )?;
        let messages = messages
            .query_map([chat], read)?
            .collect::<Result<_, _>>()?;
        Ok(messages)
    }
}

/// The fixed names of a message and of its tool calls.
struct Names {
    message: String,
    calls: ToolCallUids,
    answered_call: Option<String>,
}

impl Names {
    /// Takes the names that the message has, and makes the missing ones. `open` has the calls of the messages before
    /// it, and gets those of this one.
    fn new(message: &NewMessage, open: &mut OpenCalls) -> Self {
        let mut calls = complete(&message.tool_call_uids);
        let mut answered_call = filled(message.tool_call_uid.as_deref());
        if message.role == Role::ASSISTANT && !message.tool_calls.is_empty() {
            name_calls(&mut calls, &message.tool_calls);
            open.add(&message.tool_calls, &calls);
        } else if message.role == Role::USER {
            open.close();
        } else if message.role == Role::TOOL && answered_call.is_none() {
            let id = message.tool_call_id.as_deref();
            answered_call = id.and_then(|id| open.uid(id));
        }
        Self {
            message: filled(message.message_uid.as_deref()).map_or_else(random_name, str::to_owned),
            answered_call: answered_call.map(str::to_owned),
            calls,
        }
    }
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

/// Refuses a chat that goes on under another name.
fn check_open(change: &Transaction<'_>, chat: &SessionId) -> Result<(), StoreError> {
    let is_closed = change
        .prepare_cached(
            "SELECT 1 FROM sessions WHERE id = ? AND ended_at IS NOT NULL AND end_reason = 'compression'",
        )?
        .exists([chat])?;
    if is_closed {
        return Err(StoreError::ClosedByCompression(chat.clone()));
    }
    Ok(())
}

fn insert(
    change: &Transaction<'_>,
    chat: &SessionId,
    message: &NewMessage,
    names: &Names,
    timestamp: f64,
    keeps_reasoning: bool,
) -> Result<RowId, StoreError> {
    let content = stored_content(&message.content)?;
    let tool_calls = (!message.tool_calls.is_empty())
        .then(|| python::dumps(&message.tool_calls))
        .transpose()?;
    let identity = display_identity(message, &content, tool_calls.as_deref(), timestamp);
    let mut absorbed: Vec<&str> = Vec::new();
    for uid in &message.absorbed_message_uids {
        if !uid.is_empty() && !absorbed.contains(&uid.as_str()) {
            absorbed.push(uid);
        }
    }
    let absorbed = (!absorbed.is_empty())
        .then(|| python::dumps(&absorbed))
        .transpose()?;
    let call_uids = (!names.calls.is_empty())
        .then(|| python::dumps(&names.calls))
        .transpose()?;
    let text = |text: &Option<String>| text.clone().filter(|_| keeps_reasoning);
    let json = |value: &Option<Value>| -> serde_json::Result<_> {
        let value = value.as_ref().filter(|_| keeps_reasoning);
        value.map_or(Ok(None), stored_reasoning)
    };
    let inserted = change
        .prepare_cached(
            "INSERT INTO messages (session_id, role, content, tool_call_id, tool_calls, tool_name,
                 effect_disposition, timestamp, token_count, finish_reason, reasoning, reasoning_content,
                 reasoning_details, codex_reasoning_items, codex_message_items, platform_message_id, observed,
                 _compressed_summary, active, api_content, display_kind, display_metadata, display_identity,
                 message_uid, absorbed_message_uids, tool_call_uids, tool_call_uid)
             VALUES (:chat, :role, :content, :tool_call_id, :tool_calls, :tool_name, :effect_disposition,
                 :timestamp, :token_count, :finish_reason, :reasoning, :reasoning_content, :reasoning_details,
                 :codex_reasoning_items, :codex_message_items, :platform_message_id, :observed,
                 :compressed_summary, 1, :api_content, :display_kind, :display_metadata, :display_identity,
                 :message_uid, :absorbed_message_uids, :tool_call_uids, :tool_call_uid)",
        )?
        .insert(named_params! {
            ":chat": chat,
            ":role": message.role,
            ":content": content,
            ":tool_call_id": message.tool_call_id,
            ":tool_calls": tool_calls,
            ":tool_name": message.tool_name,
            ":effect_disposition": message.effect_disposition,
            ":timestamp": timestamp,
            ":token_count": message.token_count,
            ":finish_reason": message.finish_reason,
            ":reasoning": text(&message.reasoning),
            ":reasoning_content": text(&message.reasoning_content),
            ":reasoning_details": json(&message.reasoning_details)?,
            ":codex_reasoning_items": json(&message.codex_reasoning_items)?,
            ":codex_message_items": json(&message.codex_message_items)?,
            ":platform_message_id": filled(message.platform_message_id.as_deref()),
            ":observed": message.observed,
            ":compressed_summary": message.compressed_summary,
            ":api_content": message.api_content,
            ":display_kind": message.display_kind,
            ":display_metadata": display_metadata(message)?,
            ":display_identity": identity,
            ":message_uid": names.message,
            ":absorbed_message_uids": absorbed,
            ":tool_call_uids": call_uids,
            ":tool_call_uid": names.answered_call,
        });
    let row = match inserted {
        Ok(row) => RowId(row),
        // A message needs its chat. This is the only rule of the table that another table can break.
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.extended_code.get() == ffi::SQLITE_CONSTRAINT_FOREIGNKEY =>
        {
            return Err(StoreError::NoSession(chat.clone()));
        }
        Err(error) => return Err(error.into()),
    };
    // A trigger can give a message the place of another one that looks the same. A new message has its own place.
    change
        .prepare_cached(
            "UPDATE messages SET display_order = id WHERE id = ? AND display_order != id",
        )?
        .execute([row])?;
    Ok(row)
}

/// Counts the new messages in their chat.
fn count(
    change: &Transaction<'_>,
    chat: &SessionId,
    messages: usize,
    tool_calls: usize,
) -> rusqlite::Result<()> {
    change
        .prepare_cached(
            "UPDATE sessions SET message_count = message_count + ?, tool_call_count = tool_call_count + ?
                 WHERE id = ?",
        )?
        .execute((messages, tool_calls, chat))?;
    Ok(())
}

/// The time of the message, or `now` if it has none that makes sense.
fn stored_time(timestamp: Option<f64>, now: f64) -> f64 {
    let Some(timestamp) = timestamp else {
        return now;
    };
    let Some(timestamp) = time::trusted(timestamp) else {
        warn!(
            timestamp,
            "the time of a message makes no sense, so the message gets the time of the write"
        );
        return now;
    };
    // The file has no `-0.0`, so the check sum of the message must not see it.
    if timestamp == 0.0 { 0.0 } else { timestamp }
}

/// The content as it stands in the file. A text that looks like JSON content is JSON in the file.
fn stored_content(content: &Value) -> serde_json::Result<Cell> {
    Ok(match content {
        Value::Null => Cell::Null,
        Value::Bool(is_true) => Cell::Integer((*is_true).into()),
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(number), _) => Cell::Integer(number),
            (None, Some(number)) => Cell::Real(number),
            (None, None) => Cell::Text(number.to_string()),
        },
        Value::String(text) if !text.starts_with(JSON) => Cell::Text(text.clone()),
        Value::String(_) | Value::Array(_) | Value::Object(_) => {
            Cell::Text(format!("{JSON}{}", python::dumps(content)?))
        }
    })
}

/// The thinking as it stands in the file. An empty value is not stored.
fn stored_reasoning(value: &Value) -> serde_json::Result<Option<String>> {
    let is_empty = match value {
        Value::Null => true,
        Value::Bool(is_true) => !is_true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(items) => items.is_empty(),
    };
    match value {
        _ if is_empty => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        value => python::dumps(value).map(Some),
    }
}

fn display_metadata(message: &NewMessage) -> serde_json::Result<Option<String>> {
    let mut data = Cow::Borrowed(&message.display_metadata);
    if !message.data_use.is_empty() {
        data.to_mut()
            .insert(DATA_USE.to_owned(), message.data_use.clone().into());
    }
    stored_object(&data)
}

fn read(row: &Row<'_>) -> rusqlite::Result<Message> {
    let id: RowId = row.get("id")?;
    let content: Option<String> = cell(row, "content")?;
    let tool_calls: Option<String> = cell(row, "tool_calls")?;
    let display_metadata: Option<String> = cell(row, "display_metadata")?;
    Ok(Message {
        id,
        role: row.get("role")?,
        content: content.map_or(Value::Null, |text| shown_content(id, text)),
        timestamp: cell(row, "timestamp")?,
        tool_call_id: cell(row, "tool_call_id")?,
        tool_calls: tool_calls.map_or_else(Vec::new, |calls| shown_calls(id, &calls)),
        tool_name: cell(row, "tool_name")?,
        effect_disposition: cell(row, "effect_disposition")?,
        token_count: cell(row, "token_count")?,
        finish_reason: cell(row, "finish_reason")?,
        reasoning: cell(row, "reasoning")?,
        reasoning_content: cell(row, "reasoning_content")?,
        reasoning_details: cell(row, "reasoning_details")?,
        codex_reasoning_items: cell(row, "codex_reasoning_items")?,
        codex_message_items: cell(row, "codex_message_items")?,
        platform_message_id: cell(row, "platform_message_id")?,
        observed: cell::<Option<bool>>(row, "observed")?.unwrap_or_default(),
        compressed_summary: cell(row, "_compressed_summary")?,
        api_content: cell(row, "api_content")?,
        display_kind: cell(row, "display_kind")?,
        display_metadata: display_metadata.map_or_else(Map::new, |data| shown_data(id, data)),
        message_uid: cell(row, "message_uid")?,
        absorbed_message_uids: cell(row, "absorbed_message_uids")?,
        tool_call_uids: cell(row, "tool_call_uids")?,
        tool_call_uid: cell(row, "tool_call_uid")?,
    })
}

fn shown_calls(row: RowId, calls: &str) -> Vec<Value> {
    if let Some(Value::Array(calls)) = python::loads(calls) {
        return calls;
    }
    warn!(
        row = row.0,
        "the stored tool calls are damaged, so the message has none"
    );
    Vec::new()
}

/// The content from its stored form. A text that only looks like JSON stays a text.
fn shown_content(row: RowId, text: String) -> Value {
    let Some(json) = text.strip_prefix(JSON) else {
        return text.into();
    };
    python::loads(json).unwrap_or_else(|| {
        warn!(
            row = row.0,
            "the stored content is damaged, so it stays as it is"
        );
        text.into()
    })
}

/// The display data from its stored form. An older Hermes put the JSON into a JSON text one time too often.
fn shown_data(row: RowId, data: String) -> Map<String, Value> {
    let mut data = Value::String(data);
    for _ in 0..2 {
        if let Value::String(text) = &data {
            data = python::loads(text).unwrap_or_default();
        }
    }
    if let Value::Object(data) = data {
        return data;
    }
    warn!(
        row = row.0,
        "the stored display data is damaged, so it is not used"
    );
    Map::new()
}
