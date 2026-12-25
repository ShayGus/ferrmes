//! The tables of the file.
//!
//! The scripts are those of Hermes (MIT, see `test-kit/HERMES-LICENSE`): `test-kit/store_oracle.py` writes them.

mod columns;
pub(crate) mod meta;

use std::{collections::HashMap, path::Path};

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{
    Batch, Connection, ErrorCode, OptionalExtension, fallible_iterator::FallibleIterator,
    types::ValueRef,
};
use tracing::debug;
use uuid::Uuid;

use crate::{
    StoreError,
    error::{is_operational, sqlite_message},
    hermes_format::LOG,
};

/// The tables, and the indexes that need no later column.
const DECLARED: &str = include_str!("declared.sql");
const META_INDEXES: &str = include_str!("meta_indexes.sql");
/// What needs a column that [`columns::add_missing`] can have added a moment ago.
const LATER_OBJECTS: &str = include_str!("later_objects.sql");
const LIST_REVISION: &str = include_str!("list_revision.sql");
/// The version of the tables that Hermes v1.0.8 makes.
const VERSION: i64 = 35;
/// The name of the file. A copy of the file has the same name.
const GENERATION: &str = "db_file_generation";

/// `Connection::table_exists` does not see the tables that another program made a moment ago.
pub(crate) fn exists(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM sqlite_schema LIMIT 1")?
        .exists([])
}

fn has_version_table(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'schema_version'")?
        .exists([])
}

/// Refuses the tables of an older Hermes.
pub(crate) fn check_version(conn: &Connection) -> Result<(), StoreError> {
    if !has_version_table(conn)? {
        return Ok(());
    }
    match version(conn)? {
        Some(version) if version < VERSION => Err(StoreError::TooOld(version)),
        _ => Ok(()),
    }
}

fn version(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_one("SELECT MAX(version) FROM schema_version", [], |row| {
        row.get(0)
    })
}

/// Makes what is missing, without the search indexes. A complete file stays as it is, and this does not wait for a
/// program that writes to it.
pub(crate) fn complete(conn: &Connection, folder: &Path) -> Result<(), StoreError> {
    conn.execute_batch(DECLARED)?;
    columns::add_missing(conn, folder)?;
    conn.execute_batch(META_INDEXES)?;
    if !conn.prepare("SELECT 1 FROM messages LIMIT 1")?.exists([])? {
        // In a file with many messages this would take long. Hermes does it later, between other work.
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_messages_session_any_uid \
             ON messages(session_id, message_uid) WHERE message_uid IS NOT NULL",
        )?;
    }
    let index = conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_messages_platform_msg_id \
         ON messages(session_id, platform_message_id) WHERE platform_message_id IS NOT NULL",
    );
    match index {
        Err(error) if is_operational(&error) => {
            let error = sqlite_message(&error);
            debug!(target: LOG, "idx_messages_platform_msg_id create skipped: {error}");
        }
        index => index?,
    }
    run_without_settled_triggers(conn, LATER_OBJECTS)?;
    run_without_settled_triggers(conn, LIST_REVISION)?;
    Ok(())
}

/// Writes the version of the tables into a new file.
pub(crate) fn mark_new(conn: &Connection) -> rusqlite::Result<()> {
    if version(conn)?.is_some() {
        return Ok(());
    }
    conn.execute("INSERT INTO schema_version (version) VALUES (?)", [VERSION])?;
    for (key, value) in [
        ("store_instance_id", Uuid::new_v4().to_string()),
        ("store_created_at_utc", creation_time(Utc::now())),
        // Hermes repairs older files one time. A new file needs no repair.
        ("message_uid_backfill", "1".to_owned()),
        ("legacy_refusal_repair", "1".to_owned()),
    ] {
        meta::set_if_missing(conn, key, &value)?;
    }
    Ok(())
}

/// No two chats can have the same title.
pub(crate) fn make_titles_unique(conn: &Connection) -> Result<(), StoreError> {
    let index = conn.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_sessions_title_unique ON sessions(title) WHERE title IS NOT NULL",
    );
    match index {
        // Only an older Hermes made two such chats, and Hermes v1.0.8 gives one of them a new title.
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
            Err(StoreError::TooOld(VERSION))
        }
        Err(error) if !is_operational(&error) => Err(error.into()),
        _ => Ok(()),
    }
}

/// Gives the file its name and its number, if it has none, and returns the number. Hermes sees by the number that
/// somebody put another file in this place.
pub(crate) fn name_file(conn: &Connection) -> Result<u32, StoreError> {
    // First a read: also a write that changes nothing waits for other programs.
    let generation = || {
        conn.prepare_cached("SELECT value FROM state_meta WHERE key = ?")?
            .query_row([GENERATION], |row| match row.get_ref(0)? {
                ValueRef::Null | ValueRef::Blob([]) => Ok(String::new()),
                ValueRef::Text(_) => row.get(0),
                cell => Ok(crate::hermes_format::repr::cell_repr(cell)),
            })
            .optional()
    };
    let mut name = generation()?.unwrap_or_default();
    if name.is_empty() {
        let new = Uuid::new_v4().simple().to_string();
        meta::set_if_missing(conn, GENERATION, &new)?;
        // Another program can have been faster. A row without a name stays as it is.
        name = generation()?.filter(|name| !name.is_empty()).unwrap_or(new);
    }
    let number = application_id(conn)?;
    if number != 0 {
        return Ok(number);
    }
    let start: String = name.chars().take(8).collect();
    let number = crate::hermes_format::parse_hex(&start)
        .ok_or(StoreError::InvalidGeneration(start))?
        & 0x7FFF_FFFF;
    let number = number.max(1);
    conn.pragma_update(None, "application_id", number)?;
    Ok(number)
}

pub(crate) fn application_id(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "application_id", |row| {
        Ok(row.get::<_, i32>(0)?.cast_unsigned())
    })
}

/// Runs a script, but leaves out each trigger that the file has in the same form. The scripts of Hermes drop a trigger
/// and make it again, so that a new form replaces an old one. In a complete file, this would wait for other programs.
fn run_without_settled_triggers(conn: &Connection, script: &str) -> rusqlite::Result<()> {
    const DROP: &str = "DROP TRIGGER IF EXISTS ";
    const CREATE: &str = "CREATE TRIGGER IF NOT EXISTS ";

    let stored: HashMap<String, String> = conn
        .prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'trigger'")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut old_trigger = None;
    let mut batch = Batch::new(conn, script);
    while let Some(statement) = batch.next()? {
        let statement = statement.expanded_sql().unwrap_or_default();
        let statement = statement.trim();
        if statement.starts_with(DROP) {
            old_trigger = Some(statement.to_owned());
            continue;
        }
        if let Some(trigger) = statement.strip_prefix(CREATE) {
            let name = trigger.split_whitespace().next().unwrap_or_default();
            let sql = format!("CREATE TRIGGER {}", trigger.trim_end_matches(';'));
            if stored.get(name) == Some(&sql) {
                old_trigger = None;
                continue;
            }
        }
        if let Some(old_trigger) = old_trigger.take() {
            conn.execute_batch(&old_trigger)?;
        }
        conn.execute_batch(statement)?;
    }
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
