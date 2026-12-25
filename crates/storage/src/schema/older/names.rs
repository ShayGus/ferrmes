//! Gives a fixed name to each message that an older Hermes saved without one.

use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::{StoreError, hermes_format::for_sqlite, schema::meta, store::open::TIME_FOR_OLD_ROWS};

/// In `state_meta`: all messages have a name.
pub(in crate::schema) const DONE: &str = "message_uid_backfill";
/// In `state_meta`: the messages up to this row have one.
const PLACE: &str = "message_uid_backfill_id";

/// One statement for all messages of a large file would stop other programs for minutes. So there are parts.
const ROWS: i128 = 2000;

pub(super) fn give_to_messages(conn: &Connection) -> Result<(), StoreError> {
    give_for(conn, ROWS, TIME_FOR_OLD_ROWS)
}

fn give_for(conn: &Connection, rows: i128, longest: Duration) -> Result<(), StoreError> {
    if meta::has(conn, DONE)? {
        return Ok(());
    }
    let mut done = meta::integer(conn, PLACE)?.unwrap_or_default();
    // Not the id: a file from an even older form has texts there.
    let last = conn.query_one("SELECT MAX(rowid) FROM messages", [], |row| {
        row.get::<_, Option<i64>>(0)
    })?;
    let last = last.unwrap_or_default().into();
    let deadline = Instant::now() + longest;
    while done < last {
        conn.prepare_cached(
            "UPDATE messages SET message_uid = lower(hex(randomblob(16)))
             WHERE rowid > ? AND rowid <= ? AND message_uid IS NULL",
        )?
        .execute((for_sqlite(done)?, for_sqlite(done + rows)?))?;
        done += rows;
        if done < last && Instant::now() >= deadline {
            meta::set(conn, PLACE, &done.to_string())?;
            return Ok(());
        }
    }
    meta::set(conn, DONE, "1")?;
    meta::delete(conn, PLACE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Store, StoreOptions};

    use super::*;

    /// The numbers are those of `test_legacy_rows_are_backfilled_in_bounded_slices_across_opens` in Hermes. If the last
    /// message is at the end of a part, no other part follows.
    #[test]
    fn a_large_file_gets_its_names_in_parts() -> Result<(), Box<dyn std::error::Error>> {
        for (messages, counts) in [(5, &[2, 4, 5][..]), (4, &[2, 4])] {
            let home = tempfile::tempdir()?;
            let path = home.path().join("state.db");
            drop(Store::open(&path, StoreOptions::default())?);
            let conn = Connection::open(&path)?;
            conn.execute_batch(&format!(
                "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 1);
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {messages})
                 INSERT INTO messages (session_id, role, content, timestamp) SELECT 's', 'user', 'text', i FROM n;
                 UPDATE messages SET message_uid = NULL;
                 DELETE FROM state_meta WHERE key = 'message_uid_backfill'"
            ))?;
            let names = || {
                conn.prepare(
                    "SELECT message_uid FROM messages WHERE message_uid IS NOT NULL ORDER BY id",
                )?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()
            };
            let mut before = Vec::new();
            for count in counts {
                assert!(!meta::has(&conn, DONE)?);
                give_for(&conn, 2, Duration::ZERO)?;
                let now = names()?;
                assert_eq!(now.len(), *count);
                assert!(now.starts_with(&before));
                before = now;
            }
            assert!(meta::has(&conn, DONE)? && !meta::has(&conn, PLACE)?);
        }
        Ok(())
    }
}
