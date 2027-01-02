//! Hermes copies `created_source` to older chats so a list filtered by source can find the root after compression.

use std::sync::LazyLock;

use ferrmes_types::SessionId;
use rusqlite::{
    Connection, Transaction,
    types::{Value, ValueRef},
};

use crate::{
    StoreError,
    columns::{Cells, is_truthy},
};

/// The most parent links Hermes follows in one walk.
const CHAIN_CAP: usize = 1000;

/// See `is_next_part.sql`. A statement has `/*is_next_part*/` in place of it.
pub(super) const IS_NEXT_PART: &str = include_str!("is_next_part.sql");
static STEP: LazyLock<String> =
    LazyLock::new(|| include_str!("chain_step.sql").replace("/*is_next_part*/", IS_NEXT_PART));

/// The last part of a chat that Hermes made shorter, or the chat itself.
pub(crate) fn tip(conn: &Connection, session: &SessionId) -> Result<SessionId, StoreError> {
    let last = parts(conn, session)?.pop();
    Ok(last.unwrap_or_else(|| session.clone()))
}

/// The chat and the parts after it, the last one at the end.
pub(super) fn parts(conn: &Connection, session: &SessionId) -> Result<Vec<SessionId>, StoreError> {
    let mut parts = vec![session.clone()];
    let mut current = session.clone();
    let mut step = conn.prepare_cached(&STEP)?;
    for _ in 0..CHAIN_CAP {
        let mut rows = step.query([current.as_str()])?;
        let Some(row) = rows.next()? else { break };
        let child: String = row.get(0)?;
        let Ok(child) = SessionId::new(child) else {
            break;
        };
        if parts.contains(&child) {
            break;
        }
        parts.push(child.clone());
        current = child;
    }
    Ok(parts)
}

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
    let mut step = tx.prepare_cached(&STEP)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The query runs at each write of a chat. In a file with many chats, a read of all of them takes milliseconds.
    #[test]
    fn the_search_for_an_ancestor_without_a_source_reads_only_the_chain() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../schema/declared.sql"))
            .unwrap();
        let query = include_str!("unset_ancestor.sql");
        let plan: Vec<String> = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
            .unwrap()
            .query_map(("tip", "cli", CHAIN_CAP), |row| row.get("detail"))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            plan.iter().any(|step| step.contains("sessions")),
            "{plan:?}"
        );
        // `up` is the chain itself.
        let mut scans = plan.iter().filter(|step| step.starts_with("SCAN"));
        assert!(
            scans.all(|step| step.split_whitespace().any(|word| word == "up")),
            "{plan:?}"
        );
    }
}
