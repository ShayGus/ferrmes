//! The tables of the file.

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, Transaction};
use uuid::Uuid;

use crate::StoreError;

/// Made by Hermes: see `test-kit/store_oracle.py`.
const TABLES: &str = include_str!("tables.sql");
/// The version of the tables that Hermes v1.0.8 makes.
const VERSION: i64 = 35;

/// `Connection::table_exists` does not see the tables that another program made a moment ago.
pub(crate) fn exists(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'schema_version'")?
        .exists([])
}

/// Refuses the tables of an older Hermes.
pub(crate) fn check_version(conn: &Connection) -> Result<(), StoreError> {
    let version = conn.query_one("SELECT MAX(version) FROM schema_version", [], |row| {
        row.get(0)
    })?;
    if version < VERSION {
        return Err(StoreError::TooOld(version));
    }
    Ok(())
}

/// Fills a new file as Hermes does.
pub(crate) fn create(tx: &Transaction<'_>) -> Result<(), StoreError> {
    tx.execute_batch(TABLES)?;
    tx.execute("INSERT INTO schema_version VALUES (?)", [VERSION])?;
    let generation = Uuid::new_v4();
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false);
    let mut insert = tx.prepare("INSERT INTO state_meta (key, value) VALUES (?, ?)")?;
    for (key, value) in [
        ("store_instance_id", Uuid::new_v4().to_string()),
        ("store_created_at_utc", now),
        // Hermes repairs older files one time. A new file needs no repair.
        ("message_uid_backfill", "1".to_owned()),
        ("legacy_refusal_repair", "1".to_owned()),
        ("fts_storage_version", "3".to_owned()),
        ("db_file_generation", generation.simple().to_string()),
    ] {
        insert.execute((key, value))?;
    }
    // Hermes sees by this number that somebody put another file in this place. It must not be 0.
    let (start, ..) = generation.as_fields();
    tx.pragma_update(None, "application_id", (start & 0x7FFF_FFFF).max(1))?;
    Ok(())
}
