//! The tables of the file.
//!
//! The scripts are those of Hermes (MIT, see `test-kit/HERMES-LICENSE`): `test-kit/store_oracle.py` writes them.

pub(crate) mod columns;
pub(crate) mod meta;
mod older;

use std::{collections::HashMap, path::Path};

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{
    Batch, Connection, OptionalExtension,
    fallible_iterator::FallibleIterator,
    types::{Value, ValueRef},
};
use tracing::{debug, warn};
use uuid::Uuid;

use crate::{
    StoreError,
    error::{if_it_works, is_operational, sqlite_message},
    files::folder_of,
    hermes_format::{LOG, show_path},
    refusals,
    search_index::{Place, SearchIndex, remove_retired},
};

pub(crate) use older::{make_titles_unique, marks, next_title};

/// The tables, and the indexes that need no later column.
const DECLARED: &str = include_str!("declared.sql");
const META_INDEXES: &str = include_str!("meta_indexes.sql");
/// What needs a column that [`columns::add_missing`] can have added a moment ago.
const LATER_OBJECTS: &str = include_str!("later_objects.sql");
const LIST_REVISION: &str = include_str!("list_revision.sql");
/// The version of the tables that Hermes v1.0.8 makes.
pub(crate) const VERSION: i64 = 35;
/// The name of the file. A copy of the file has the same name.
const GENERATION: &str = "db_file_generation";

/// `Connection::table_exists` does not see the tables that another program made a moment ago.
pub(crate) fn exists(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM sqlite_schema LIMIT 1")?
        .exists([])
}

pub(crate) fn version(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.prepare("SELECT version FROM schema_version LIMIT 1")?
        .query_row([], |row| row.get(0))
        .optional()
}

/// `SQLite` keeps any type in the column. Python compares each number with the steps, and stops at all else.
fn version_to_compare(conn: &Connection) -> Result<Option<i64>, StoreError> {
    let value = conn
        .prepare("SELECT version FROM schema_version LIMIT 1")?
        .query_row([], |row| row.get(0))
        .optional()?;
    let type_name = match value {
        None => return Ok(None),
        Some(Value::Integer(version)) => return Ok(Some(version)),
        // Each step is a whole number, so the part behind the point changes no comparison.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a number outside of i64 becomes the nearest one, which is on the same side of each step"
        )]
        Some(Value::Real(version)) => return Ok(Some(version.floor() as i64)),
        Some(Value::Null) => "NoneType",
        Some(Value::Text(_)) => "str",
        Some(Value::Blob(_)) => "bytes",
    };
    Err(StoreError::WrongType(format!(
        "'<' not supported between instances of '{type_name}' and 'int'"
    )))
}

/// Makes what is missing, without the search indexes. A complete file stays as it is, and this does not wait for a
/// program that writes to it.
pub(crate) fn complete(conn: &Connection, database: &Path) -> Result<(), StoreError> {
    crate::startup_progress::report(std::time::Duration::from_mins(10), "state_db_init_schema");
    let folder = folder_of(database);
    conn.execute_batch(DECLARED)?;
    // This is before the tables get a new form: `SQLite` reads each trigger again then, and it cannot read those of this
    // index.
    if remove_retired(conn)? {
        warn!(
            target: LOG,
            "Removed the retired messages_fts_cjk index; CJK search now uses the trigram index. `hermes sessions \
             optimize-storage` reclaims its disk space. {} is no longer loaded and can be deleted.",
            show_path(&folder.join("lib").join("libfts5_cjk.so")),
        );
    }
    columns::add_missing(conn, folder)?;
    older::give_scope_to_routes(conn)?;
    older::give_task_to_usage(conn)?;
    older::remove_from_resets(conn)?;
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
    if_it_works(show_hidden_messages(conn))?;
    Ok(())
}

/// Only the tables, columns and indexes that are missing. The rows stay as they are, and so does the version of the file.
pub(crate) fn add_declared(conn: &Connection, folder: &Path) -> Result<(), StoreError> {
    // An index can need a column that an old table does not have.
    columns::add_missing(conn, folder)?;
    conn.execute_batch(DECLARED)?;
    columns::add_missing(conn, folder)?;
    Ok(conn.execute_batch(META_INDEXES)?)
}

/// An older Hermes saved messages without the mark that they are visible, and then nobody saw them.
fn show_hidden_messages(conn: &Connection) -> rusqlite::Result<()> {
    // First a read: also a write that changes nothing waits for other programs.
    if conn
        .prepare("SELECT 1 FROM messages WHERE active IS NULL LIMIT 1")?
        .exists([])?
    {
        conn.execute_batch("UPDATE messages SET active = 1 WHERE active IS NULL")?;
    }
    Ok(())
}

/// Changes the rows of an older file, or writes the version of the tables into a new one.
pub(crate) fn settle_version(
    conn: &Connection,
    place: Place<'_>,
    index: &mut SearchIndex,
) -> Result<(), StoreError> {
    crate::startup_progress::report(
        std::time::Duration::from_mins(10),
        "state_db_data_migrations",
    );
    match version_to_compare(conn)? {
        Some(version) => older::change_rows(conn, place, index, version),
        None => Ok(mark_new(conn)?),
    }
}

/// Another program can have written the version of an older Hermes since the open.
pub(crate) fn raise_version(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE schema_version SET version = ?1 WHERE version < ?1",
        [VERSION],
    )?;
    Ok(())
}

fn mark_new(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("INSERT INTO schema_version (version) VALUES (?)", [VERSION])?;
    for (key, value) in [
        ("store_instance_id", Uuid::new_v4().to_string()),
        ("store_created_at_utc", creation_time(Utc::now())),
        // Hermes repairs older files one time. A new file needs no repair.
        (older::NAMES_DONE, "1".to_owned()),
        (refusals::DONE, "1".to_owned()),
    ] {
        meta::set_if_missing(conn, key, &value)?;
    }
    Ok(())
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
