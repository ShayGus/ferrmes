//! Gives saved tool results a shorter content, and keeps the full one in the archive.
//!
//! The rules are those of `persistence/sqlite/conversation/_store/prune_rewrite.py` of Hermes
//! (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_types::{Content, MessageId, SessionId, Timestamp};
use rusqlite::{OptionalExtension, Transaction, types::Value};

use super::{Fields, identity::display_identity, read, repair::snapshot};
use crate::{Store, StoreError, columns::Cells, hermes_format::content_to_cell};

const SAVED: &str = "SELECT * FROM messages WHERE id = ? AND session_id = ? AND active = 1";
/// All columns of a message, without the ones that make a row a row of the archive.
const COPIED: &str = "SELECT group_concat(name, ', ') FROM pragma_table_info('messages')
     WHERE name NOT IN ('id', 'active', 'compacted', 'display_order')";

/// A new content for the saved result of a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolRowChange {
    pub id: MessageId,
    /// What [`Appended::snapshot`](super::Appended::snapshot) or an earlier change gave for the row.
    pub snapshot: String,
    pub content: Content,
}

/// What a change needs from the row before it.
struct Saved {
    id: MessageId,
    content: Value,
    identity: Option<Vec<u8>>,
    order: i64,
}

impl Store {
    /// Changes the content of saved tool results at their place, all of them or none. A copy with the full content
    /// stays in the archive, where a search finds it. Gives the new snapshot of each row.
    ///
    /// # Errors
    ///
    /// [`StoreError::RowMoved`] if another program changed a row since its snapshot, or if it is no visible tool
    /// result of the chat. Also if a content cannot be encoded, or if the file does not work.
    pub fn change_tool_rows(
        &mut self,
        session: &SessionId,
        changes: &[ToolRowChange],
    ) -> Result<Vec<String>, StoreError> {
        self.write(|tx| {
            // A row that moved refuses the whole group before the first write.
            let saved = changes
                .iter()
                .map(|change| saved(tx, session, change))
                .collect::<Result<Vec<_>, _>>()?;
            let columns: String = tx.query_row(COPIED, [], |row| row.get(0))?;
            saved
                .into_iter()
                .zip(changes)
                .map(|(saved, change)| {
                    let content = content_to_cell(&change.content)?;
                    if content == saved.content {
                        return Ok(change.snapshot.clone());
                    }
                    change_row(tx, session, &saved, &content, &columns)
                })
                .collect()
        })
    }
}

fn saved(
    tx: &Transaction<'_>,
    session: &SessionId,
    change: &ToolRowChange,
) -> Result<Saved, StoreError> {
    let row = tx
        .prepare_cached(SAVED)?
        .query_row((change.id.get(), session.as_str()), |row| {
            let is_same = row.get_ref("role")?.as_bytes_or_null()? == Some(b"tool")
                && snapshot(row)? == change.snapshot;
            let order: Option<i64> = row.get("display_order")?;
            Ok(is_same.then_some(Saved {
                id: change.id,
                content: row.get("content")?,
                identity: row.get("display_identity")?,
                order: order.unwrap_or(change.id.get()),
            }))
        })
        .optional()?;
    row.flatten().ok_or(StoreError::RowMoved(change.id))
}

fn change_row(
    tx: &Transaction<'_>,
    session: &SessionId,
    saved: &Saved,
    content: &Value,
    columns: &str,
) -> Result<String, StoreError> {
    let id = saved.id.get();
    let twin = tx
        .prepare_cached(&format!(
            "INSERT INTO messages ({columns}, active, compacted) SELECT {columns}, 0, 1 FROM messages WHERE id = ?"
        ))?
        .insert([id])?;
    // The change of the content fires a trigger that takes the place from each visible row with the old identity: the
    // twin and the copies of earlier changes. They get it back.
    let peers: Vec<(i64, Option<i64>)> = if saved.identity.is_some() {
        tx.prepare_cached(
            "SELECT id, display_order FROM messages WHERE session_id = ? AND id <> ? AND display_identity = ?
                 AND (active = 1 OR compacted = 1)",
        )?
        .query_map((session.as_str(), id, &saved.identity), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?
    } else {
        vec![(twin, Some(saved.order))]
    };
    tx.prepare_cached("UPDATE messages SET content = ? WHERE id = ?")?
        .execute((content, id))?;
    let mut place = tx.prepare_cached(
        "UPDATE messages SET display_identity = ?, display_order = ? WHERE id = ?",
    )?;
    for (peer, order) in peers {
        place.execute((&saved.identity, order, peer))?;
    }
    // A list for a person shows one row for each place, the visible one first: the short content.
    let identity = identity(tx, id, content)?;
    place.execute((identity, saved.order, id))?;
    super::repair::inserted_snapshot(tx, saved.id).map_err(Into::into)
}

fn identity(tx: &Transaction<'_>, id: i64, content: &Value) -> Result<[u8; 32], StoreError> {
    let mut query = tx.prepare_cached("SELECT * FROM messages WHERE id = ?")?;
    let mut rows = query.query([id])?;
    let row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let time = Timestamp::from_secs_f64(row.get("timestamp")?);
    let row = read::repaired_message(Cells::new(row)?, &mut Vec::new())?;
    display_identity(Fields::from(&row.body), &row.details, content, None, time)
}
