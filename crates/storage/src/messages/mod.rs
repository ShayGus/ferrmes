//! The messages of a chat.

pub(crate) mod author;
mod checkpoints;
mod fields;
mod identity;
mod insert;
mod links;
pub(crate) mod read;
pub(crate) mod turn;
pub(crate) mod view;

use ferrmes_types::{
    BatchMessage, MessageId, MessageLinks, MessageUid, NewMessage, SessionId, StoredMessage,
    Timestamp,
};
use rusqlite::{Transaction, types::ValueRef};
use tracing::warn;

use crate::{Store, StoreError, columns::Cells, hermes_format::repr::float_repr};

use checkpoints::{has_checkpoint, remove_older};
use fields::Fields;
use insert::NewRow;
use links::OpenCalls;

/// What the store gave to a message of a group.
#[derive(Clone, Debug, PartialEq)]
pub struct Appended {
    pub id: MessageId,
    pub timestamp: Timestamp,
    pub uid: MessageUid,
    pub links: MessageLinks,
}

impl Store {
    /// Saves one message at the end of a chat.
    ///
    /// # Errors
    ///
    /// If the chat is missing, if it ended because Hermes made it shorter, if the message cannot be encoded,
    /// or if the file does not work.
    pub fn append(
        &mut self,
        session: &SessionId,
        message: &NewMessage,
    ) -> Result<MessageId, StoreError> {
        let fields = checked_fields(message)?;
        let links = OpenCalls::default().complete(fields, MessageLinks::default());
        let timestamp = trusted_time(message).unwrap_or_else(Timestamp::now);
        self.write(|tx| {
            check_open(tx, session)?;
            let id = NewRow {
                session,
                fields,
                details: &message.details,
                data_use: &[],
                timestamp,
                uid: &uid_or_random(message),
                links: &links,
            }
            .insert(tx)?;
            add_to_counts(tx, session, 1, fields.tool_calls.len())?;
            Ok(id)
        })
    }

    /// Saves a group of messages at the end of a chat: all of them, or none. An empty group changes nothing, also if
    /// the chat is missing.
    ///
    /// As in Hermes, a group keeps the thinking only of the assistant, also if an
    /// [`OtherMessage`](ferrmes_types::OtherMessage) has some.
    ///
    /// # Errors
    ///
    /// If the chat is missing, if it ended because Hermes made it shorter, if a message cannot be encoded,
    /// or if the file does not work.
    pub fn append_batch(
        &mut self,
        session: &SessionId,
        messages: &[BatchMessage],
    ) -> Result<Vec<Appended>, StoreError> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        // Hermes refuses a message with no role when the message is made, before the wait for the file.
        for item in messages {
            checked_fields(&item.message)?;
        }
        self.write(|tx| append_group(tx, session, messages))
    }

    /// Reads the messages that the model sees, in order. A chat without messages and an unknown chat give an empty
    /// list.
    ///
    /// # Errors
    ///
    /// The read fails if the file is inaccessible, a message ID cannot be converted to an integer,
    /// a text column contains invalid UTF-8, or a JSON integer has more than 4300 digits.
    pub fn messages(&self, session: &SessionId) -> Result<Vec<StoredMessage>, StoreError> {
        let (messages, warnings) = self.read(|conn| {
            let mut query = conn.prepare_cached(
                "SELECT * FROM messages WHERE session_id = ? AND active = 1 ORDER BY id",
            )?;
            let mut rows = query.query([session.as_str()])?;
            let mut messages = Vec::new();
            let mut warnings = Vec::new();
            let mut result = Ok(());
            while let Some(row) = rows.next()? {
                let cells = Cells::new(row)?;
                if result.is_ok() {
                    result =
                        read::message(cells, &mut warnings).map(|message| messages.push(message));
                }
            }
            Ok((result.map(|()| messages), warnings))
        })?;
        warn_all(warnings);
        messages
    }
}

fn warn_all(warnings: Vec<&'static str>) {
    for warning in warnings {
        warn!(target: crate::hermes_format::LOG, "{warning}");
    }
}

fn checked_fields(message: &NewMessage) -> Result<Fields<'_>, StoreError> {
    let fields = Fields::from(&message.body);
    if fields.role.as_str().is_empty() {
        return Err(StoreError::NoRole);
    }
    Ok(fields)
}

fn append_group(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &[BatchMessage],
) -> Result<Vec<Appended>, StoreError> {
    for item in messages {
        checked_fields(&item.message)?;
    }
    check_open(tx, session)?;
    let appended = insert_batch(tx, session, messages)?;
    let fields = messages
        .iter()
        .map(|message| Fields::from(&message.message.body));
    let newest_checkpoint = fields
        .clone()
        .zip(&appended)
        .rfind(|(fields, _)| has_checkpoint(*fields));
    if let Some((_, newest)) = newest_checkpoint {
        remove_older(tx, session, newest.id)?;
    }
    let tool_calls = fields.map(|fields| fields.tool_calls.len()).sum();
    add_to_counts(tx, session, messages.len(), tool_calls)?;
    Ok(appended)
}

fn insert_batch(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &[BatchMessage],
) -> Result<Vec<Appended>, StoreError> {
    let mut clock = Timestamp::now();
    let mut open_calls = OpenCalls::default();
    let mut appended = Vec::with_capacity(messages.len());
    for BatchMessage {
        message,
        links,
        data_use,
    } in messages
    {
        let fields = Fields::from(&message.body).in_batch();
        let links = open_calls.complete(fields, links.clone());
        let uid = uid_or_random(message);
        let timestamp = trusted_time(message).unwrap_or(clock);
        clock = clock.max(timestamp).just_after();
        let id = NewRow {
            session,
            fields,
            details: &message.details,
            data_use,
            timestamp,
            uid: &uid,
            links: &links,
        }
        .insert(tx)?;
        appended.push(Appended {
            id,
            timestamp,
            uid,
            links,
        });
    }
    Ok(appended)
}

/// The time of the message. Hermes does not save a time that makes no sense.
fn trusted_time(message: &NewMessage) -> Option<Timestamp> {
    let time = message.timestamp?;
    if time.is_trusted() {
        return Some(time);
    }
    let seconds = float_repr(time.as_secs_f64());
    warn!(target: "hermes_cli.timefmt", "Ignoring corrupt message timestamp {seconds}");
    None
}

fn uid_or_random(message: &NewMessage) -> MessageUid {
    message.uid.clone().unwrap_or_else(MessageUid::random)
}

/// Refuses a chat that goes on under another id.
pub(crate) fn check_open(tx: &Transaction<'_>, session: &SessionId) -> Result<(), StoreError> {
    let mut query = tx.prepare_cached("SELECT ended_at, end_reason FROM sessions WHERE id = ?")?;
    if let Some(row) = query.query([session.as_str()])?.next()? {
        let cells = Cells::new(row)?;
        if cells.get("ended_at")? != ValueRef::Null
            && cells.get("end_reason")? == ValueRef::Text(b"compression")
        {
            return Err(StoreError::ClosedByCompression(session.clone()));
        }
    }
    Ok(())
}

fn add_to_counts(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: usize,
    tool_calls: usize,
) -> rusqlite::Result<()> {
    if tool_calls > 0 {
        tx.prepare_cached(
            "UPDATE sessions SET message_count = message_count + ?, tool_call_count = tool_call_count + ?
                 WHERE id = ?",
        )?
        .execute((messages, tool_calls, session.as_str()))?;
    } else {
        tx.prepare_cached("UPDATE sessions SET message_count = message_count + ? WHERE id = ?")?
            .execute((messages, session.as_str()))?;
    }
    Ok(())
}
