//! The chats that a program works on now.
//!
//! A program that runs a turn has a lease for it, and one that makes a chat shorter has a lock. Both end at a time of
//! their own, because the program can stop without this step.

use ferrmes_types::Timestamp;
use rusqlite::{Connection, OptionalExtension};

use crate::{files::lock_file::is_holder_gone, schema::marks};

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

/// Whether a program works on the chat now. This deletes the lease and the lock of a program that is gone, so a late
/// write of it does not count any more.
pub(crate) fn is_busy(conn: &Connection, chat: &str) -> rusqlite::Result<bool> {
    // All parts of a chat have one lease.
    let parts = earlier_parts(conn, chat)?;
    let first_part = parts.last().map_or(chat, String::as_str);
    Ok(is_held(conn, "compression_locks", "session_id", chat)?
        || is_held(conn, "session_turn_leases", "conversation_id", first_part)?)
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
        Ok(())
    }
}
