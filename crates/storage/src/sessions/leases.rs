//! The chats that a program works on now.
//!
//! A program that runs a turn has a lease for it, and one that makes a chat shorter has a lock. Both end at a time of
//! their own, because the program can stop without this step.

use ferrmes_types::{Json, JsonError, Timestamp};
use rusqlite::{Connection, OptionalExtension, types::Value};

use crate::{StoreError, files::lock_file::is_holder_gone, schema::marks};

/// The older parts of a chat that Hermes made shorter, from the newest one to the first one. A branch, a chat after a
/// reset and the chat of a helper have no older parts.
pub(crate) fn earlier_parts(conn: &Connection, chat: &str) -> rusqlite::Result<Vec<String>> {
    let mut query = conn.prepare(&format!(
        "SELECT p.id FROM sessions c JOIN sessions p ON p.id = c.parent_session_id
         WHERE c.id = ? AND p.id != '' AND p.end_reason = 'compression' AND {}",
        marks::is_next_part("c", "p"),
    ))?;
    let mut parts: Vec<String> = Vec::new();
    loop {
        let part = parts.last().map_or(chat, String::as_str);
        let parent: Option<String> = query.query_row([part], |row| row.get(0)).optional()?;
        match parent {
            // A damaged file can have a circle.
            Some(parent) if parent != chat && !parts.contains(&parent) => parts.push(parent),
            _ => return Ok(parts),
        }
    }
}

/// The first part of a chat. The lease of a turn has its name, because all parts are one chat.
///
/// Hermes reads the marks here with Python, and for [`earlier_parts`] with `SQLite`. The two disagree about settings that
/// only one of them can read, for example with `NaN`.
fn lease_owner(conn: &Connection, chat: &str) -> Result<String, StoreError> {
    let parts = parts_to_first(conn, chat)?;
    Ok(parts.into_iter().next_back().unwrap_or_default())
}

/// The chat and its older parts, as Python reads the marks. See [`lease_owner`].
pub(crate) fn parts_to_first(conn: &Connection, chat: &str) -> Result<Vec<String>, StoreError> {
    let mut query = conn.prepare(
        "SELECT p.id, c.source, c.model_config FROM sessions c JOIN sessions p ON p.id = c.parent_session_id
         WHERE c.id = ? AND p.id != '' AND p.end_reason = 'compression'",
    )?;
    let mut parts = vec![chat.to_owned()];
    loop {
        let part = parts.last().map_or(chat, String::as_str);
        let row = query
            .query_row([part], |row| {
                let source: Value = row.get(1)?;
                Ok((row.get::<_, String>(0)?, source, row.get::<_, Value>(2)?))
            })
            .optional()?;
        match row {
            Some((parent, source, config))
                if source != Value::Text("tool".to_owned())
                    && !parts.contains(&parent)
                    && !has_mark(&config, &parent)? =>
            {
                parts.push(parent);
            }
            _ => return Ok(parts),
        }
    }
}

/// Whether the settings say that the chat is a branch of the parent, its helper, or a new chat after a reset.
fn has_mark(config: &Value, parent: &str) -> Result<bool, JsonError> {
    let Value::Text(config) = config else {
        return Ok(false);
    };
    let config = match Json::parse(config) {
        Err(JsonError::Syntax { .. }) => return Ok(false),
        config => config?,
    };
    Ok(marks::OF_OTHER_CHATS
        .iter()
        .filter_map(|name| config.get(name)?.to_text())
        .any(|named| named.as_str() == Ok(parent)))
}

/// Whether a program works on the chat now. This deletes the lease and the lock of a program that is gone, so a late
/// write of it does not count any more.
pub(crate) fn is_busy(conn: &Connection, chat: &str) -> Result<bool, StoreError> {
    if is_held(conn, "compression_locks", "session_id", chat)? {
        return Ok(true);
    }
    let owner = lease_owner(conn, chat)?;
    Ok(is_held(
        conn,
        "session_turn_leases",
        "conversation_id",
        &owner,
    )?)
}

fn is_held(conn: &Connection, table: &str, column: &str, chat: &str) -> rusqlite::Result<bool> {
    let row = conn
        .prepare(&format!(
            "SELECT holder, expires_at FROM {table} WHERE {column} = ?"
        ))?
        .query_row([chat], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })
        .optional()?;
    let Some((holder, expires_at)) = row else {
        return Ok(false);
    };
    if expires_at > Timestamp::now().as_secs_f64() && !is_holder_gone(&holder) {
        return Ok(true);
    }
    conn.execute(
        &format!("DELETE FROM {table} WHERE {column} = ? AND holder = ?"),
        [chat, &holder],
    )?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use crate::{Store, StoreOptions};

    use super::*;

    #[test]
    fn a_circle_of_parts_ends() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        drop(Store::open(&path, StoreOptions::default())?);
        let conn = Connection::open(&path)?;
        conn.pragma_update(None, "foreign_keys", false)?;
        conn.execute_batch(
            "INSERT INTO sessions (id, source, started_at, end_reason, parent_session_id) VALUES
                 ('a', 'cli', 1, 'compression', 'b'), ('b', 'cli', 1, 'compression', 'c'),
                 ('c', 'cli', 1, 'compression', 'a'), ('last', 'cli', 1, NULL, 'a')",
        )?;
        assert_eq!(earlier_parts(&conn, "a")?, ["b", "c"]);
        assert_eq!(earlier_parts(&conn, "last")?, ["a", "b", "c"]);
        assert_eq!(lease_owner(&conn, "a")?, "c");
        assert_eq!(lease_owner(&conn, "last")?, "c");
        Ok(())
    }
}
