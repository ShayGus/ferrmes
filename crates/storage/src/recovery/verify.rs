//! Checks the new file: its pages, its tables, its search indexes and the number of its rows.

use std::path::Path;

use rusqlite::{
    Connection, params_from_iter,
    types::{Value as Cell, ValueRef},
};
use serde_json::{Map, Value, json};

use crate::{
    error::sqlite_message,
    repair::{self, Health},
    schema,
    search_index::{INDEX_VERSION, VERSION_KEY},
};

use super::{
    cleanup::Cleaned,
    cursor::{Cursor, Record},
    facts,
    tables::{self, GENERATED_KEYS, Status, TableCopy},
};

/// What the new file must have.
pub(super) struct Expected<'a> {
    pub(super) counts: &'a [(&'static str, i64)],
    pub(super) copies: &'a [(&'static str, TableCopy)],
    /// Whether a file without all rows is good too.
    pub(super) is_partial: bool,
    pub(super) cleaned: Option<&'a Cleaned>,
}

#[derive(Debug, Default)]
pub(super) struct Verification {
    pub(super) is_healthy: bool,
    pub(super) is_complete: bool,
    pub(super) has_loss: bool,
    pub(super) errors: Vec<String>,
    pub(super) warnings: Vec<String>,
    facts: Map<String, Value>,
}

impl Verification {
    pub(super) fn of(output: &Path, expected: &Expected<'_>) -> rusqlite::Result<Self> {
        let mut found = Self::default();
        let problem = match repair::check(output) {
            Health::Works => None,
            Health::Damaged { reason, .. } | Health::Unknown(reason) => Some(reason),
        };
        found.note("opens_cleanly", problem.is_none());
        if let Some(problem) = problem {
            found
                .errors
                .push(format!("database health probe: {problem}"));
        }
        let conn = super::open_copy(output)?;
        let checked = found
            .check_structure(&conn)
            .and_then(|()| found.count_rows(&conn, expected))
            .and_then(|()| found.check_indexes(&conn));
        if let Err(error) = checked {
            let error = format!("verification query failed: {}", sqlite_message(&error));
            found.errors.push(error);
        }
        found.is_healthy = found.errors.is_empty();
        found.is_complete = found.is_healthy && !found.has_loss;
        Ok(found)
    }

    pub(super) fn source_changed(&mut self) {
        let error = "the source database bundle changed during recovery";
        self.errors.push(error.to_owned());
    }

    pub(super) fn report(&self) -> Value {
        let mut report = self.facts.clone();
        report.extend(facts(&json!({
            "healthy": self.is_healthy,
            "complete": self.is_complete,
            "loss_detected": self.has_loss,
            "errors": self.errors,
            "warnings": self.warnings,
        })));
        report.into()
    }

    fn note(&mut self, name: &str, value: impl Into<Value>) {
        self.facts.insert(name.to_owned(), value.into());
    }

    fn check_structure(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let lines: Vec<String> = conn
            .prepare("PRAGMA integrity_check")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if lines != ["ok"] {
            let error = "PRAGMA integrity_check did not return exactly 'ok'";
            self.errors.push(error.to_owned());
        }
        self.note("integrity_check", lines);
        let lost: Vec<Value> = read(conn, "PRAGMA foreign_key_check")?
            .iter()
            .map(|row| row.iter().map(to_json).collect())
            .collect();
        if !lost.is_empty() {
            self.errors.push("foreign key violations remain".to_owned());
        }
        self.note("foreign_key_check", lost);
        self.note("journal_mode", tables::journal(conn)?);
        let version = schema::version(conn)?;
        if version != Some(schema::VERSION) {
            let version = version.map_or_else(|| "None".to_owned(), |version| version.to_string());
            self.errors.push(format!(
                "schema version is {version}, expected {}",
                schema::VERSION
            ));
        }
        self.note("schema_version", version);

        let entries = read(
            conn,
            "SELECT key, value FROM state_meta WHERE key LIKE 'fts_%'",
        )?;
        let entries: Map<_, _> = entries
            .iter()
            .filter_map(|row| match row.as_slice() {
                [Cell::Text(key), value] => Some((key.clone(), to_json(value))),
                _ => None,
            })
            .collect();
        if entries.get(VERSION_KEY) != Some(&json!(INDEX_VERSION)) {
            let error = "fresh FTS storage version was not established";
            self.errors.push(error.to_owned());
        }
        let pending: Vec<_> = GENERATED_KEYS
            .into_iter()
            .filter(|key| {
                key.starts_with("fts_") && *key != VERSION_KEY && entries.contains_key(*key)
            })
            .collect();
        if !pending.is_empty() {
            let error = "derived FTS transition markers remain in the recovered database";
            self.errors.push(error.to_owned());
        }
        self.note("pending_fts_keys", pending);
        self.note("fts_meta", entries);
        Ok(())
    }

    fn check_indexes(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let mut checks = Map::new();
        for index in ["messages_fts", "messages_fts_trigram"] {
            if tables::columns(conn, index)?.is_empty() {
                continue;
            }
            let checked = conn
                .execute(
                    &format!("INSERT INTO \"{index}\" (\"{index}\") VALUES ('integrity-check')"),
                    [],
                )
                .and_then(|_| {
                    conn.prepare(&format!(
                        "SELECT 1 FROM \"{index}\" WHERE \"{index}\" MATCH '\"\"' LIMIT 1"
                    ))?
                    .exists([])
                });
            let text = match checked {
                Ok(_) => "ok".to_owned(),
                Err(error) => {
                    let error = sqlite_message(&error);
                    self.errors
                        .push(format!("{index} integrity check failed: {error}"));
                    error
                }
            };
            checks.insert(index.to_owned(), text.into());
        }
        self.note("fts_checks", checks);
        Ok(())
    }

    /// Lost rows are an error, or only a warning if the person takes a part of the rows.
    fn lose(&mut self, message: String, is_soft: bool) {
        if is_soft {
            self.warnings.push(message);
            self.has_loss = true;
        } else {
            self.errors.push(message);
        }
    }

    fn count_rows(&mut self, conn: &Connection, expected: &Expected<'_>) -> rusqlite::Result<()> {
        let mut counts = Map::new();
        for table in tables::all() {
            if !tables::columns(conn, table)?.is_empty() {
                counts.insert(table.to_owned(), tables::count(conn, table)?.into());
            }
        }
        self.note("table_counts", counts.clone());
        for table in ["sessions", "messages", tables::DELIVERIES] {
            let mut all = expected.counts.iter();
            let expected_count = all.find_map(|(name, count)| (*name == table).then_some(*count));
            let count = counts.get(table).and_then(Value::as_i64);
            if let Some(must_be) = expected_count
                && count != Some(must_be)
            {
                let count = count.map_or_else(|| "None".to_owned(), |count| count.to_string());
                self.lose(
                    format!("{table} count is {count}, expected {must_be}"),
                    expected.is_partial,
                );
            }
        }
        let nothing = Cleaned::default();
        let cleaned = expected.cleaned.unwrap_or(&nothing);
        // Nobody can read the chats, but all messages are there. This is a loss, and the file works.
        let has_only_made_chats = cleaned.made_chats > 0
            && counts.get("sessions") == Some(&json!(cleaned.made_chats))
            && counts.get("messages") == Some(&json!(cleaned.kept_messages))
            && cleaned.removed_messages == 0;
        for (table, copy) in expected.copies {
            let is_tolerable = match copy.status {
                Status::Missing | Status::Complete => continue,
                Status::Partial => true,
                Status::Failed => match *table {
                    "sessions" => has_only_made_chats,
                    table => table != "messages",
                },
            };
            self.lose(
                format!("{table} copy status is {}", copy.status.name()),
                expected.is_partial && is_tolerable,
            );
        }
        if cleaned.lost_links > 0 {
            let count = cleaned.lost_links;
            self.lose(
                format!("{count} orphaned reference(s) were removed or relinked"),
                true,
            );
        }
        if cleaned.made_chats > 0 {
            self.lose(
                format!(
                    "{} session(s) could not be salvaged and were reconstructed as placeholders to retain {} message(s); \
                     their metadata (title, model, timestamps, cost) is lost",
                    cleaned.made_chats, cleaned.kept_messages
                ),
                true,
            );
        }
        Ok(())
    }
}

fn read(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<Record>> {
    let mut statement = conn.prepare(sql)?;
    let mut cursor = Cursor::new(&mut statement, params_from_iter([0; 0]))?;
    let mut rows = Vec::new();
    while let Some(row) = cursor.next()? {
        rows.push(row);
    }
    Ok(rows)
}

pub(super) fn to_json(cell: &Cell) -> Value {
    match ValueRef::from(cell) {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) | ValueRef::Blob(text) => String::from_utf8_lossy(text).into(),
    }
}
