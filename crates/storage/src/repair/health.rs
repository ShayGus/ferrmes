//! Whether a database works: its pages, its tables and its search indexes.

use std::path::Path;

use chrono::Utc;
use ferrmes_types::Timestamp;
use rusqlite::Connection;

use crate::error::{is_operational, sqlite_message};

use super::{BUSY_TIMEOUT, connect};

const INDEXES: [&str; 2] = ["messages_fts", "messages_fts_trigram"];

/// Also writes a message for a test, because a damaged search index can still be read. The message does not stay: the
/// connection ends without a commit.
pub(super) fn is_healthy(path: &Path) -> bool {
    connect(path, BUSY_TIMEOUT)
        .is_ok_and(|conn| check_reads(&conn).unwrap_or(false) && check_write(&conn))
}

fn check_reads(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row("PRAGMA journal_mode", [], |_| Ok(()))?;
    let problems = conn
        .prepare("PRAGMA integrity_check")?
        .query_map([], |row| row.get::<_, String>(0))?
        .filter(|line| !matches!(line, Ok(line) if line.eq_ignore_ascii_case("ok")))
        .count();
    if problems > 0 {
        return Ok(false);
    }
    conn.query_row("SELECT COUNT(*) FROM sessions", [], |_| Ok(()))?;
    for index in INDEXES {
        let search = conn
            .prepare(&format!(
                "SELECT 1 FROM {index} WHERE {index} MATCH '\"\"' LIMIT 1"
            ))
            .and_then(|mut query| query.exists([]));
        if search.is_err_and(|error| !is_missing_part(&error)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Each index keeps new words in memory first. The last statements write them, as a commit does.
fn check_write(conn: &Connection) -> bool {
    let write = || {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let id = format!(
            "_hermes_fts_health_probe_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        );
        let now = Timestamp::now().as_secs_f64();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at) VALUES (?, '_health_probe', ?)",
            (&id, now),
        )?;
        conn.execute(
            "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?, 'user', '_fts_health_probe', ?)",
            (&id, now),
        )?;
        for index in INDEXES {
            match conn.execute_batch(&format!("INSERT INTO {index}({index}) VALUES('flush')")) {
                Err(error) if !is_missing_part(&error) => return Err(error),
                _ => {}
            }
        }
        Ok(())
    };
    let written: rusqlite::Result<()> = write();
    // A file without tables is new, and the open makes them.
    written.map_or_else(|error| is_missing_part(&error), |()| true)
}

/// The open makes the tables and columns that a new file does not have yet.
fn is_missing_part(error: &rusqlite::Error) -> bool {
    let message = sqlite_message(error).to_lowercase();
    is_operational(error)
        && (message.contains("no such table") || message.contains("no such column"))
}
