//! The four repairs. Each one changes more than the one before it.

use std::path::Path;

use rusqlite::Connection;
use tracing::warn;

use crate::{
    error::{is_operational, sqlite_message},
    hermes_format::{LOG, show_path},
};

use super::{
    BUSY_TIMEOUT, Stopped, connect,
    health::{self, Health},
    make_durable,
};

struct Step {
    name: &'static str,
    run: fn(&Connection) -> rusqlite::Result<()>,
    success: &'static str,
    /// After the last step, the caller writes the reason.
    failure: Option<&'static str>,
}

const STEPS: [Step; 4] = [
    Step {
        name: "rebuild_fts",
        run: fill_search_indexes,
        success: "state.db FTS indexes rebuilt in place (schema preserved)",
        failure: Some("state.db FTS in-place rebuild pass failed"),
    },
    Step {
        name: "reindex_btree",
        run: make_indexes_again,
        success: "state.db B-tree indexes rebuilt via REINDEX",
        failure: Some("state.db REINDEX pass failed"),
    },
    Step {
        name: "dedup_schema",
        run: remove_double_entries,
        success: "state.db schema repaired by de-duplicating sqlite_master (FTS index preserved)",
        failure: Some("state.db dedup repair pass failed"),
    },
    Step {
        name: "drop_fts_rebuild",
        run: remove_search_indexes,
        success: "state.db schema repaired by dropping FTS schema; indexes will rebuild from messages on next open",
        failure: None,
    },
];

/// Changes the copy until it works. Returns the name of the step that did it.
pub(super) fn run(copy: &Path) -> Result<&'static str, Stopped> {
    let mut last_reason = String::new();
    for step in STEPS {
        let done = connect(copy, BUSY_TIMEOUT).and_then(|conn| (step.run)(&conn));
        if let Err(error) = done {
            last_reason = sqlite_message(&error);
            if let Some(failure) = step.failure {
                warn!(target: LOG, "{failure}: {last_reason}");
            }
            continue;
        }
        match health::check(copy) {
            Health::Works => {
                warn!(target: LOG, "{}: {}", step.success, show_path(&copy));
                return Ok(step.name);
            }
            Health::Damaged { reason, .. } => last_reason = reason,
            Health::Unknown(reason) => {
                let reason = format!("could not check repaired snapshot: {reason}");
                return Err(Stopped::new("aborted", reason, None));
            }
        }
    }
    Err(Stopped {
        reason: last_reason,
        is_a_try: true,
    })
}

fn fill_search_indexes(conn: &Connection) -> rusqlite::Result<()> {
    for index in ["messages_fts", "messages_fts_trigram"] {
        match conn.execute_batch(&format!("INSERT INTO {index}({index}) VALUES('rebuild')")) {
            Err(error) if !is_operational(&error) => return Err(error),
            // The index can be missing.
            _ => {}
        }
    }
    Ok(())
}

fn make_indexes_again(conn: &Connection) -> rusqlite::Result<()> {
    make_durable(conn);
    conn.execute_batch("REINDEX")
}

/// Keeps the first entry of each object in the list of tables.
fn remove_double_entries(conn: &Connection) -> rusqlite::Result<()> {
    edit_schema(
        conn,
        "DELETE FROM sqlite_master WHERE rowid NOT IN (SELECT MIN(rowid) FROM sqlite_master GROUP BY type, name)",
    )
}

/// The next open makes the search indexes again. On a damaged list of tables, the last statement can lose complete tables.
/// So all steps work on a copy.
fn remove_search_indexes(conn: &Connection) -> rusqlite::Result<()> {
    edit_schema(
        conn,
        "DELETE FROM sqlite_master WHERE name LIKE 'messages_fts%'",
    )?;
    make_durable(conn);
    conn.execute_batch("VACUUM")
}

/// Changes the list of tables itself. Nobody else has the copy open. When it goes back into the file, `SQLite` tells the
/// other connections to read the list again. This connection does so at once: a list that is still damaged must stop it,
/// or `VACUUM` loses the tables that it cannot read.
fn edit_schema(conn: &Connection, edit: &str) -> rusqlite::Result<()> {
    conn.execute_batch(&format!(
        "PRAGMA writable_schema=ON; {edit}; PRAGMA writable_schema=RESET"
    ))
}
