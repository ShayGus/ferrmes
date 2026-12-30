//! `state_meta`: the notes of Hermes about the file.

use ferrmes_types::SessionId;
use rusqlite::{Connection, OptionalExtension, types::Value};

use crate::{StoreError, hermes_format::cell_to_int};

pub(crate) fn get(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    let value = conn
        .prepare_cached("SELECT value FROM state_meta WHERE key = ?")?
        .query_row([key], |row| row.get::<_, Option<String>>(0));
    Ok(value.optional()?.flatten())
}

/// The value of a note, as it is. A program that is not Hermes can write bytes.
pub(crate) fn value(conn: &Connection, key: &str) -> rusqlite::Result<Option<Value>> {
    let value = conn
        .prepare_cached("SELECT value FROM state_meta WHERE key = ? AND value IS NOT NULL")?
        .query_row([key], |row| row.get(0));
    value.optional()
}

/// A note that is a whole number. For [`value`], a note without a value is missing, and here it is damaged, as in Hermes.
pub(crate) fn integer(conn: &Connection, key: &str) -> Result<Option<i128>, StoreError> {
    conn.prepare_cached("SELECT value FROM state_meta WHERE key = ?")?
        .query_row([key], |row| Ok(cell_to_int(row.get_ref(0)?)))
        .optional()?
        .transpose()
}

pub(crate) fn has(conn: &Connection, key: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM state_meta WHERE key = ?")?
        .exists([key])
}

pub(crate) fn set(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    if write_again(conn, key, value)? {
        return Ok(());
    }
    conn.prepare_cached(
        "INSERT INTO state_meta (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )?
    .execute((key, value))?;
    Ok(())
}

/// Writes a note again that already has this value. Returns whether it has.
///
/// The `SQLite` 3.53.1 of Hermes writes such a change into the log. The newer one here leaves it out, so a log that is
/// completely copied would not start again, and a damaged header would stay in it.
fn write_again(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<bool> {
    let written = conn
        .prepare_cached(
            "INSERT OR REPLACE INTO state_meta (rowid, key, value)
             SELECT rowid, key, value FROM state_meta WHERE key = ? AND value = ?",
        )?
        .execute((key, value))?;
    Ok(written == 1)
}

/// Returns whether the note had the expected value, and has the new one now.
pub(crate) fn replace(
    conn: &Connection,
    key: &str,
    expected: &str,
    value: &str,
) -> rusqlite::Result<bool> {
    if expected == value {
        return write_again(conn, key, value);
    }
    let changed = conn
        .prepare_cached("UPDATE state_meta SET value = ? WHERE key = ? AND value = ?")?
        .execute((value, key, expected))?;
    Ok(changed == 1)
}

/// Two programs can do this at the same time. The first one wins.
pub(crate) fn set_if_missing(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.prepare_cached("INSERT OR IGNORE INTO state_meta (key, value) VALUES (?, ?)")?
        .execute((key, value))?;
    Ok(())
}

/// The notes of the chats that start with this ASCII text, by the names of the chats. A broken name is left out.
pub(crate) fn of_chats(
    conn: &Connection,
    prefix: &str,
) -> rusqlite::Result<Vec<(SessionId, String)>> {
    let mut query = conn.prepare_cached(
        "SELECT substr(key, ?1), value FROM state_meta
         WHERE substr(key, 1, ?1 - 1) = ?2 AND value IS NOT NULL ORDER BY key",
    )?;
    let notes = query.query_map((prefix.len() + 1, prefix), |row| {
        Ok((row.get::<_, String>(0)?, row.get(1)?))
    })?;
    let notes = notes.collect::<rusqlite::Result<Vec<_>>>()?;
    let notes = notes.into_iter();
    Ok(notes
        .filter_map(|(chat, note)| Some((SessionId::new(chat).ok()?, note)))
        .collect())
}

pub(crate) fn delete(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM state_meta WHERE key = ?")?
        .execute([key])?;
    Ok(())
}
