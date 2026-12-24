//! Checkpoints of the provider.
//!
//! The Responses API can make a long chat shorter itself. Then each answer brings a checkpoint of about 120 KB, and
//! only the newest one is ever sent back. So the file keeps only that one.

use ferrmes_types::{MessageId, ProviderJson, Role, SessionId};
use rusqlite::Transaction;
use serde_json::Value;

use super::Fields;
use crate::{
    StoreError, columns,
    hermes_format::{is_blank, json},
};

/// The message is an answer that has a checkpoint. An empty one does not replace the last good one.
pub(super) fn has_checkpoint(fields: Fields<'_>) -> bool {
    let items = fields
        .reasoning
        .and_then(|reasoning| reasoning.codex_reasoning_items.as_ref());
    *fields.role == Role::Assistant
        && matches!(items, Some(ProviderJson::Value(Value::Array(items)))
            if items.iter().any(|item| is_checkpoint(item) && has_content(item)))
}

/// Removes the checkpoints from the older answers of the chat.
pub(super) fn remove_older(
    tx: &Transaction<'_>,
    session: &SessionId,
    newest: MessageId,
) -> Result<(), StoreError> {
    let older: Vec<(i64, Option<String>)> = tx
        .prepare_cached(
            "SELECT id, codex_reasoning_items FROM messages WHERE session_id = ? AND active = 1
                 AND role = 'assistant' AND id < ? AND codex_reasoning_items LIKE '%\"compaction\"%'",
        )?
        .query_map((session.as_str(), newest.get()), |row| {
            Ok((row.get("id")?, columns::value(row, "codex_reasoning_items")?))
        })?
        .collect::<Result<_, _>>()?;
    for (id, text) in older {
        // Hermes also leaves a damaged text as it is.
        let Some(Ok(mut items)) = text.map(|text| json::from_str::<Vec<Value>>(&text)) else {
            continue;
        };
        let count = items.len();
        items.retain(|item| !is_checkpoint(item));
        if items.len() < count {
            tx.prepare_cached("UPDATE messages SET codex_reasoning_items = ? WHERE id = ?")?
                .execute((json::to_string_if_any(&items)?, id))?;
        }
    }
    Ok(())
}

fn is_checkpoint(item: &Value) -> bool {
    item.get("type").and_then(Value::as_str) == Some("compaction")
}

fn has_content(item: &Value) -> bool {
    let content = item.get("encrypted_content").and_then(Value::as_str);
    content.is_some_and(|content| !is_blank(content))
}
