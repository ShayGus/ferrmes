//! The messages of a chat.

mod checkpoints;
mod fields;
mod identity;
mod insert;
mod links;
mod read;

use ferrmes_types::{
    BatchMessage, MessageId, MessageLinks, MessageUid, NewMessage, SessionId, StoredMessage,
    Timestamp,
};
use rusqlite::Transaction;

use crate::{Store, StoreError};

use checkpoints::{has_checkpoint, remove_older};
use fields::Fields;
use insert::NewRow;
use links::OpenCalls;

/// The least time between two messages of a group that come without a time, in seconds.
const STEP: f64 = 1e-6;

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
    /// or if the file does not work. See [`Content::Number`](ferrmes_types::Content::Number) for integer limits.
    pub fn append(
        &mut self,
        session: &SessionId,
        message: &NewMessage,
    ) -> Result<MessageId, StoreError> {
        let fields = Fields::from(&message.body);
        let links = OpenCalls::default().complete(fields, MessageLinks::default());
        self.write(|tx| {
            check_open(tx, session)?;
            let id = NewRow {
                session,
                fields,
                details: &message.details,
                data_use: &[],
                timestamp: message.timestamp.unwrap_or_else(Timestamp::now),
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
    /// or if the file does not work. See [`Content::Number`](ferrmes_types::Content::Number) for integer limits.
    pub fn append_batch(
        &mut self,
        session: &SessionId,
        messages: &[BatchMessage],
    ) -> Result<Vec<Appended>, StoreError> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        self.write(|tx| {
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
        })
    }

    /// Reads the messages that the model sees, in order. A chat without messages and an unknown chat give an empty
    /// list.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn messages(&self, session: &SessionId) -> Result<Vec<StoredMessage>, StoreError> {
        let messages = self
            .conn
            .prepare_cached(
                "SELECT * FROM messages WHERE session_id = ? AND active = 1 ORDER BY id",
            )?
            .query_map([session.as_str()], read::message)?
            .collect::<Result<_, _>>()?;
        Ok(messages)
    }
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
        let timestamp = message.timestamp.unwrap_or(clock);
        clock = just_after(clock.max(timestamp));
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

fn uid_or_random(message: &NewMessage) -> MessageUid {
    message.uid.clone().unwrap_or_else(MessageUid::random)
}

fn just_after(time: Timestamp) -> Timestamp {
    // Only the last valid time has none after it.
    Timestamp::try_from(time.as_secs_f64() + STEP).unwrap_or(time)
}

/// Refuses a chat that goes on under another id.
fn check_open(tx: &Transaction<'_>, session: &SessionId) -> Result<(), StoreError> {
    let is_closed = tx
        .prepare_cached(
            "SELECT 1 FROM sessions WHERE id = ? AND ended_at IS NOT NULL AND end_reason = 'compression'",
        )?
        .exists([session.as_str()])?;
    if is_closed {
        return Err(StoreError::ClosedByCompression(session.clone()));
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
