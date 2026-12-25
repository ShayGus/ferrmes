//! Hermes copies `created_source` to older chats so a list filtered by source can find the root after compression.

use ferrmes_types::SessionId;
use rusqlite::{
    Transaction,
    types::{Value, ValueRef},
};

use crate::columns::{Cells, is_truthy};

/// The most parent links Hermes follows in one walk.
const CHAIN_CAP: usize = 1000;

/// Whether the chat still needs a source.
fn unset(source: &Value) -> bool {
    matches!(source, Value::Null)
        || matches!(source, Value::Text(text) if matches!(text.as_str(), "" | "unknown" | "local"))
}

/// Reads the parent and the source of a chat.
fn created(tx: &Transaction<'_>, id: &Value) -> rusqlite::Result<Option<(Value, Value)>> {
    let mut query =
        tx.prepare_cached("SELECT parent_session_id, created_source FROM sessions WHERE id = ?")?;
    let mut rows = query.query([id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    Cells::validate_text(row)?;
    Ok(Some((row.get(0)?, row.get(1)?)))
}

/// Copies the source up the chain while each child is the preferred continuation.
pub(super) fn stamp_ancestors(tx: &Transaction<'_>, id: &SessionId) -> rusqlite::Result<()> {
    let mut current = Value::Text(id.as_str().to_owned());
    let Some((mut parent, surface)) = created(tx, &current)? else {
        return Ok(());
    };
    if unset(&surface)
        || !tx
            .prepare_cached(include_str!("unset_ancestor.sql"))?
            .exists((&current, &surface, CHAIN_CAP))?
    {
        return Ok(());
    }
    let mut step = tx.prepare_cached(include_str!("chain_step.sql"))?;
    for _ in 0..CHAIN_CAP {
        if !is_truthy((&parent).into()) {
            break;
        }
        let Some((next, source)) = created(tx, &parent)? else {
            break;
        };
        if source != surface && !unset(&source) {
            break;
        }
        let mut children = step.query([&parent])?;
        let Some(child) = children.next()? else {
            break;
        };
        Cells::validate_text(child)?;
        if child.get_ref(0)? != ValueRef::from(&current) {
            break;
        }
        if source != surface {
            tx.prepare_cached("UPDATE sessions SET created_source = ? WHERE id = ?")?
                .execute((&surface, &parent))?;
        }
        current = parent;
        parent = next;
    }
    Ok(())
}
