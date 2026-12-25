//! The tables of the file.

use chrono::{DateTime, SecondsFormat, Utc};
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
    let now = creation_time(Utc::now());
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

fn creation_time(now: DateTime<Utc>) -> String {
    let precision = if now.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    now.to_rfc3339_opts(precision, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_time_matches_hermes_state_meta() {
        for (nanos, expected) in [
            (0, "2026-01-02T03:04:05+00:00"),
            (999, "2026-01-02T03:04:05+00:00"),
            (123_000_000, "2026-01-02T03:04:05.123000+00:00"),
            (1_000, "2026-01-02T03:04:05.000001+00:00"),
        ] {
            let now = "2026-01-02T03:04:05Z".parse::<DateTime<Utc>>().unwrap()
                + chrono::Duration::nanoseconds(nanos);
            assert_eq!(creation_time(now), expected);
        }
    }
}
