//! The messages of a chat.

pub(crate) mod archives;
pub(crate) mod author;
pub(crate) mod cells;
mod checkpoints;
pub(crate) mod client;
pub(crate) mod cursor;
mod display_order;
mod fields;
mod generations;
mod identity;
mod insert;
pub(crate) mod links;
pub(crate) mod pages;
pub(crate) mod read;
mod repair;
pub(crate) mod rewind;
mod tool_preview;
pub(crate) mod tool_rows;
pub(crate) mod turn;
pub(crate) mod view;
mod wire;

use std::{collections::HashSet, num::NonZeroUsize};

use ferrmes_types::{
    BatchMessage, BatchReplay, MessageId, MessageLinks, MessageUid, NewMessage, SessionId,
    StoredMessage, Timestamp,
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
    pub uid: Option<MessageUid>,
    pub links: MessageLinks,
    pub disposition: RowDisposition,
    pub snapshot: Option<String>,
    pub canonical: Option<CanonicalRow>,
}

/// How Hermes labels a row outcome in a batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowDisposition {
    Appended,
    Repaired,
    Adopted,
}

/// What the caller takes back from an existing row.
#[derive(Clone, Debug, PartialEq)]
pub enum CanonicalRow {
    Version(Box<StoredMessage>),
    Content(ferrmes_types::Content),
    Metadata {
        kind: Option<String>,
        values: Option<ferrmes_types::JsonObject>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchUids {
    pub message: Option<MessageUid>,
    pub links: MessageLinks,
}

/// Already committed rows and IDs prepared before a batch failed.
#[derive(Debug, thiserror::Error)]
#[error("{source}")]
pub struct BatchError {
    #[source]
    pub source: Box<StoreError>,
    pub committed: Vec<Appended>,
    pub uids: Vec<BatchUids>,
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
        self.append_batch_with(session, messages, None)
            .map_err(|error| *error.source)
    }

    /// Appends a batch with a limit for the number of inputs in each transaction.
    ///
    /// # Errors
    ///
    /// Returns an error with the progress already committed.
    pub fn append_batch_with(
        &mut self,
        session: &SessionId,
        messages: &[BatchMessage],
        chunk_rows: Option<NonZeroUsize>,
    ) -> Result<Vec<Appended>, BatchError> {
        let mut messages = messages.to_vec();
        let chunk_rows = chunk_rows.map_or(messages.len().max(1), NonZeroUsize::get);
        let mut committed = Vec::with_capacity(messages.len());
        let result = (|| {
            for item in &messages {
                checked_fields(&item.message)?;
            }
            if chunk_rows < messages.len() {
                let mut calls = OpenCalls::default();
                for item in &mut messages {
                    item.links = calls.complete(
                        Fields::from(&item.message.body),
                        std::mem::take(&mut item.links),
                    );
                }
            }
            for chunk in messages.chunks_mut(chunk_rows) {
                let mut warnings = Vec::new();
                let result = self.write(|tx| {
                    warnings.clear();
                    write_chunk(tx, session, chunk, &mut warnings)
                });
                warn_all(warnings);
                let chunk = result?;
                // Hermes resolves batch outcomes after committing the transcript transaction.
                if chunk.missing_address {
                    return Err(StoreError::MissingBatchAddress);
                }
                committed.extend(chunk.rows);
            }
            Ok(())
        })();
        match result {
            Ok(()) => Ok(committed),
            Err(source) => Err(BatchError {
                source: Box::new(source),
                committed,
                uids: messages
                    .into_iter()
                    .map(|item| BatchUids {
                        message: item.message.uid,
                        links: item.links,
                    })
                    .collect(),
            }),
        }
    }

    /// Saves the messages that the model sees in one chat also in another one, which has none yet. They keep their times and
    /// their ids, so a program knows that they are the same.
    ///
    /// # Errors
    ///
    /// As for [`messages`](Self::messages) and [`append_batch`](Self::append_batch).
    pub fn copy_messages(&mut self, from: &SessionId, to: &SessionId) -> Result<(), StoreError> {
        let messages = self
            .messages(from)?
            .into_iter()
            .map(|message| BatchMessage {
                message: NewMessage {
                    body: message.body,
                    timestamp: message.timestamp,
                    uid: message.uid,
                    details: message.details,
                },
                links: message.links,
                data_use: Vec::new(),
                replay: BatchReplay::Fresh,
            });
        let messages: Vec<_> = messages.collect();
        self.append_batch(to, &messages)?;
        Ok(())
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
            let mut decode = Ok(());
            let mut ids = Ok(());
            while let Some(row) = rows.next()? {
                let cells = Cells::new(row)?;
                // Hermes fetches every row, decodes the transcript, then converts the IDs.
                decode = decode.and_then(|()| {
                    let message = read::decoded_message(cells, &mut warnings)?;
                    ids = std::mem::replace(&mut ids, Ok(()))
                        .and_then(|()| message.map(|message| messages.push(message)));
                    Ok(())
                });
            }
            Ok((decode.and(ids).map(|()| messages), warnings))
        })?;
        warn_all(warnings);
        messages
    }
}

pub(crate) fn warn_all(warnings: Vec<&'static str>) {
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
    let mut warnings = Vec::new();
    let result = write_chunk(tx, session, &mut messages.to_vec(), &mut warnings);
    warn_all(warnings);
    let chunk = result?;
    if chunk.missing_address {
        return Err(StoreError::MissingBatchAddress);
    }
    Ok(chunk.rows)
}

#[derive(Default)]
struct Chunk {
    rows: Vec<Appended>,
    missing_address: bool,
}

fn write_chunk(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &mut [BatchMessage],
    warnings: &mut Vec<&'static str>,
) -> Result<Chunk, StoreError> {
    if messages.is_empty() {
        return Ok(Chunk::default());
    }
    for item in &*messages {
        checked_fields(&item.message)?;
    }
    check_open(tx, session)?;
    let mut pending = resolve_chunk(tx, session, messages, warnings)?;
    let mut clock = Timestamp::now();
    let mut open_calls = OpenCalls::default();
    let mut counts = (0, 0);
    let mut newest_checkpoint = None;
    for (item, row) in messages
        .iter_mut()
        .zip(&mut pending)
        .filter(|(_, pending)| matches!(pending, PendingRow::Insert))
    {
        let fields = Fields::from(&item.message.body).in_batch();
        item.links = open_calls.complete(fields, std::mem::take(&mut item.links));
        let timestamp = trusted_time(&item.message).unwrap_or(clock);
        clock = clock.max(timestamp).just_after();
        let uid = item.message.uid.get_or_insert_with(MessageUid::random);
        let id = NewRow {
            session,
            fields,
            details: &item.message.details,
            data_use: &item.data_use,
            timestamp,
            uid,
            links: &item.links,
        }
        .insert(tx)?;
        counts.0 += 1;
        counts.1 += fields.tool_calls.len();
        if has_checkpoint(fields) {
            newest_checkpoint = Some(id);
        }
        *row = PendingRow::Ready(Appended {
            id,
            timestamp,
            uid: Some(uid.clone()),
            links: item.links.clone(),
            disposition: RowDisposition::Appended,
            snapshot: None,
            canonical: None,
        });
    }
    if let Some(id) = newest_checkpoint {
        remove_older(tx, session, id)?;
    }
    if counts.0 > 0 {
        add_to_counts(tx, session, counts.0, counts.1)?;
    }
    finish_chunk(tx, session, messages, pending, counts.0)
}

// Hermes stamps a skipped restored message from the active row after all writes in its chunk.
#[expect(
    clippy::large_enum_variant,
    reason = "Inline outcomes avoid a heap allocation for each message in the chunk"
)]
enum PendingRow {
    Insert,
    Restored,
    MissingAddress,
    Ready(Appended),
}

fn finish_chunk(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &mut [BatchMessage],
    pending: Vec<PendingRow>,
    inserted: usize,
) -> Result<Chunk, StoreError> {
    let mut chunk = Chunk::default();
    for (item, pending) in messages.iter_mut().zip(pending) {
        let row = match pending {
            PendingRow::Ready(mut row) => {
                if row.disposition == RowDisposition::Appended {
                    row.snapshot = Some(repair::inserted_snapshot(tx, row.id)?);
                }
                Some(row)
            }
            PendingRow::Restored => repair::restored_outcome(tx, session, item)?,
            PendingRow::MissingAddress | PendingRow::Insert => None,
        };
        if let Some(row) = &row {
            item.message.uid.clone_from(&row.uid);
            item.links.clone_from(&row.links);
        } else {
            chunk.missing_address = true;
        }
        chunk.rows.extend(row);
    }
    if !chunk.missing_address && inserted > 0 && inserted < chunk.rows.len() {
        // Hermes labels the highest distinct outcome IDs as appended, even when an unresolved target outranks an insert.
        let mut ids: Vec<_> = chunk.rows.iter().map(|row| row.id).collect();
        ids.sort_unstable();
        ids.dedup();
        let cutoff = ids[ids.len() - inserted];
        for row in &mut chunk.rows {
            if row.id >= cutoff {
                row.disposition = RowDisposition::Appended;
            } else if row.disposition == RowDisposition::Appended {
                row.disposition = RowDisposition::Repaired;
            }
        }
    }
    Ok(chunk)
}

fn resolve_chunk(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &[BatchMessage],
    warnings: &mut Vec<&'static str>,
) -> Result<Vec<PendingRow>, StoreError> {
    let mut pending = Vec::with_capacity(messages.len());
    let limits = repair::later_checkpoints(tx, session, messages)?;
    let restored_uids: HashSet<_> = messages
        .iter()
        .filter(|item| matches!(item.replay, BatchReplay::Restored { .. }))
        .filter_map(|item| item.message.uid.clone())
        .collect();
    for (item, limit) in messages.iter().zip(limits) {
        let row = if let Some(row) = repair::existing(tx, session, item, warnings)? {
            PendingRow::Ready(row)
        } else if item
            .message
            .uid
            .as_ref()
            .is_some_and(|uid| restored_uids.contains(uid))
            && repair::restored(
                tx,
                session,
                item,
                Fields::from(&item.message.body).in_batch(),
                limit,
                warnings,
            )?
        {
            match (&item.replay, item.message.timestamp) {
                (BatchReplay::Restored { .. }, _) => PendingRow::Restored,
                (BatchReplay::Addressed { target, snapshot }, Some(timestamp)) => {
                    PendingRow::Ready(Appended {
                        id: *target,
                        timestamp,
                        uid: item.message.uid.clone(),
                        links: item.links.clone(),
                        disposition: RowDisposition::Repaired,
                        snapshot: Some(snapshot.clone().unwrap_or_default()),
                        canonical: None,
                    })
                }
                _ => PendingRow::MissingAddress,
            }
        } else {
            PendingRow::Insert
        };
        pending.push(row);
    }
    Ok(pending)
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
            return Err(StoreError::ClosedByCompression {
                session: session.clone(),
                tip: crate::sessions::compression::tip(tx, session)?,
            });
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
