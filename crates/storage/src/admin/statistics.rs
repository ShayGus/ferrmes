//! Numbers about the file, for a report.

use std::{fs, io};

use rusqlite::{Connection, types::ValueRef};
use serde_json::{Map, Value};
use tracing::debug;

use crate::{
    error::sqlite_message,
    files::{LOG, beside, live::LiveConnection},
    hermes_format::{LOG as HERMES_LOG, cell_to_int, show_path},
    search_index::{self, HIGH_WATER, PROGRESS, SUBSTRINGS, WORDS},
};

use super::StoreAdmin;

/// Each number is `None` if nobody could read it. The others are there all the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Statistics {
    /// The size of the file when the complete log is in it.
    pub logical_size: Option<i64>,
    pub pages: Option<i64>,
    pub free_pages: Option<i64>,
    /// The size of the write-ahead log.
    pub log_size: Option<u64>,
    pub journal: Option<String>,
    pub messages: Option<i64>,
    pub sessions: Option<i64>,
    /// The names of the search indexes that the file has.
    pub indexes: Option<Vec<&'static str>>,
    /// Whether a search index has an old form, or a change of its form did not end.
    pub can_renew_index: bool,
    /// A damaged search index waits for other programs to end.
    pub waiting_rebuild: Option<WaitingRebuild>,
}

/// Why the store did not repair a damaged search index yet. The values are those that Hermes wrote into the file.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitingRebuild(Map<String, Value>);

impl WaitingRebuild {
    /// The value as Python prints it, or `None` if it is missing, empty or zero.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<String> {
        fn show(value: &Value) -> String {
            match value {
                Value::Null => "None".to_owned(),
                Value::Bool(true) => "True".to_owned(),
                Value::Bool(false) => "False".to_owned(),
                Value::Number(number) => number.to_string(),
                Value::String(text) => crate::str_repr(text.as_str()),
                Value::Array(values) => {
                    format!(
                        "[{}]",
                        values.iter().map(show).collect::<Vec<_>>().join(", ")
                    )
                }
                Value::Object(values) => {
                    let values = values.iter().map(|(key, value)| {
                        format!("{}: {}", crate::str_repr(key.as_str()), show(value))
                    });
                    format!("{{{}}}", values.collect::<Vec<_>>().join(", "))
                }
            }
        }
        let value = self.0.get(key)?;
        let is_empty = match value {
            Value::Null | Value::Bool(false) => true,
            Value::Bool(true) => false,
            Value::Number(number) => number.as_f64() == Some(0.0),
            Value::String(text) => text.is_empty(),
            Value::Array(values) => values.is_empty(),
            Value::Object(values) => values.is_empty(),
        };
        match value {
            _ if is_empty => None,
            Value::String(text) => Some(text.clone()),
            value => Some(show(value)),
        }
    }
}

impl StoreAdmin {
    /// Only reads, so another program can use the file.
    #[must_use]
    pub fn statistics(&self) -> Statistics {
        let log_size = match fs::metadata(beside(&self.path, LOG)) {
            Ok(file) => Some(file.len()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(0),
            Err(_) => None,
        };
        let open = || {
            let conn = LiveConnection::read_only(&self.path)?;
            conn.busy_timeout(std::time::Duration::from_secs(2))?;
            Ok(conn)
        };
        match open() {
            Ok(conn) => Statistics {
                log_size,
                ..read(&conn)
            },
            Err(error) => {
                let error: rusqlite::Error = error;
                debug!(
                    target: HERMES_LOG,
                    "collect_state_db_stats: cannot open {} read-only: {}",
                    show_path(&self.path),
                    sqlite_message(&error),
                );
                Statistics {
                    log_size,
                    ..Statistics::default()
                }
            }
        }
    }
}

fn read(conn: &Connection) -> Statistics {
    let number = |sql: &str| conn.query_row(sql, [], |row| row.get::<_, i64>(0)).ok();
    let pages = number("PRAGMA page_count");
    let high_water = note(conn, HIGH_WATER);
    let is_unfinished =
        high_water.is_some_and(|last| note(conn, PROGRESS).unwrap_or_default() < last);
    Statistics {
        logical_size: pages
            .zip(number("PRAGMA page_size"))
            .map(|(pages, size)| pages * size),
        pages,
        free_pages: number("PRAGMA freelist_count"),
        log_size: None,
        journal: conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .ok(),
        messages: number("SELECT COUNT(*) FROM messages"),
        sessions: number("SELECT COUNT(*) FROM sessions"),
        indexes: indexes(conn).ok(),
        can_renew_index: is_unfinished
            || search_index::has_old_tables(conn).unwrap_or_default()
            || search_index::waits_for_user(conn).unwrap_or_default(),
        waiting_rebuild: waiting_rebuild(conn),
    }
}

/// A search index itself is not read: it can be damaged.
fn indexes(conn: &Connection) -> rusqlite::Result<Vec<&'static str>> {
    let names = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name IN (?, ?)")?
        .query_map([WORDS, SUBSTRINGS], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok([WORDS, SUBSTRINGS]
        .into_iter()
        .filter(|index| names.iter().any(|name| name == index))
        .collect())
}

fn note(conn: &Connection, key: &str) -> Option<i128> {
    conn.query_row("SELECT value FROM state_meta WHERE key = ?", [key], |row| {
        Ok(match row.get_ref(0)? {
            ValueRef::Null => None,
            value => cell_to_int(value).ok(),
        })
    })
    .ok()?
}

fn waiting_rebuild(conn: &Connection) -> Option<WaitingRebuild> {
    let text: String = conn
        .query_row(
            "SELECT value FROM state_meta WHERE key = ? LIMIT 1",
            [search_index::DEFERRAL],
            |row| row.get(0),
        )
        .ok()?;
    match serde_json::from_str(&text).ok()? {
        Value::Object(values) => Some(WaitingRebuild(values)),
        _ => None,
    }
}
