//! Checkpoints of the provider.
//!
//! The Responses API can make a long chat shorter itself. Then each answer brings a checkpoint of about 120 KB, and
//! only the newest one is ever sent back. So the file keeps only that one.

use ferrmes_types::{Json, MessageId, ProviderJson, Role, SessionId, Wtf8Buf};
use rusqlite::{Transaction, types::Value as Cell};
use tracing::warn;

use super::Fields;
use crate::{
    StoreError,
    hermes_format::{LOG, is_blank, json},
};

/// The message is an answer that has a checkpoint. An empty one does not replace the last good one.
pub(super) fn has_checkpoint(fields: Fields<'_>) -> bool {
    let items = fields
        .reasoning
        .and_then(|reasoning| reasoning.codex_reasoning_items.as_ref());
    let Some(ProviderJson::Value(items)) = items else {
        return false;
    };
    let items = items.to_items().unwrap_or_default();
    *fields.role == Role::Assistant
        && items
            .iter()
            .any(|item| is_checkpoint(item) && has_content(item))
}

/// Removes the checkpoints from the older answers of the chat.
pub(super) fn remove_older(
    tx: &Transaction<'_>,
    session: &SessionId,
    newest: MessageId,
) -> Result<(), StoreError> {
    let older: Vec<(Cell, Cell)> = tx
        .prepare_cached(
            "SELECT id, codex_reasoning_items FROM messages WHERE session_id = ? AND active = 1
                 AND role = 'assistant' AND id < ? AND codex_reasoning_items LIKE '%\"compaction\"%'",
        )?
        .query_map((session.as_str(), newest.get()), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    for (id, cell) in older {
        let items = json::or_warn(json::from_cell((&cell).into()), || {
            warn!(target: LOG, "Ignoring malformed codex_reasoning_items on message row");
        })?;
        // Hermes leaves JSON that is no list as it is.
        if let Some(Pruned(kept)) = items.as_ref().and_then(without_checkpoints) {
            tx.prepare_cached("UPDATE messages SET codex_reasoning_items = ? WHERE id = ?")?
                .execute((kept.as_ref().map(Json::as_str), id))?;
        }
    }
    Ok(())
}

pub(super) struct Pruned(pub(super) Option<Json>);

pub(super) fn without_checkpoints(items: &Json) -> Option<Pruned> {
    let mut items = items.to_items()?;
    let count = items.len();
    items.retain(|item| !is_checkpoint(item));
    (items.len() < count).then(|| Pruned((!items.is_empty()).then(|| items.iter().collect())))
}

fn is_checkpoint(item: &Json) -> bool {
    text(item, "type").is_some_and(|kind| *kind == *"compaction")
}

fn has_content(item: &Json) -> bool {
    text(item, "encrypted_content").is_some_and(|content| !is_blank(&content))
}

fn text(item: &Json, name: &str) -> Option<Wtf8Buf> {
    item.get(name)?.to_text()
}
