//! Checkpoints of the provider.
//!
//! The Responses API can make a long chat shorter itself. Then each answer brings a checkpoint of about 120 KB, and
//! only the newest one is ever sent back. So the file keeps only that one.

use rusqlite::Transaction;
use serde_json::Value;

use crate::{NewMessage, Role, SessionId, StoreError, messages::RowId, python};

/// The place of the last answer that has a checkpoint with content.
pub(crate) fn last_with_checkpoint(messages: &[NewMessage]) -> Option<usize> {
    messages.iter().rposition(|message| {
        let items = message
            .codex_reasoning_items
            .as_ref()
            .and_then(Value::as_array);
        message.role == Role::ASSISTANT
            && items.is_some_and(|items| items.iter().any(is_checkpoint_with_content))
    })
}

/// Removes the checkpoints from the older answers of the chat.
pub(crate) fn remove_older(
    change: &Transaction<'_>,
    chat: &SessionId,
    newest: RowId,
) -> Result<(), StoreError> {
    let mut older = change.prepare_cached(
        "SELECT id, codex_reasoning_items FROM messages WHERE session_id = ? AND active = 1
             AND role = 'assistant' AND id < ? AND codex_reasoning_items LIKE '%\"compaction\"%'",
    )?;
    let older: Vec<(RowId, String)> = older
        .query_map((chat, newest), |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (row, items) in older {
        let Some(Value::Array(mut items)) = python::loads(&items) else {
            continue;
        };
        let before = items.len();
        items.retain(|item| !is_checkpoint(item));
        if items.len() == before {
            continue;
        }
        let items = (!items.is_empty())
            .then(|| python::dumps(&items))
            .transpose()?;
        change
            .prepare_cached("UPDATE messages SET codex_reasoning_items = ? WHERE id = ?")?
            .execute((items, row))?;
    }
    Ok(())
}

fn is_checkpoint(item: &Value) -> bool {
    item.get("type").and_then(Value::as_str) == Some("compaction")
}

/// An empty checkpoint does not replace the last good one.
fn is_checkpoint_with_content(item: &Value) -> bool {
    let content = item.get("encrypted_content").and_then(Value::as_str);
    is_checkpoint(item) && content.is_some_and(|content| !python::strip(content).is_empty())
}
