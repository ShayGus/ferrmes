//! The tables that a recovery knows, and the plain copy of one.

use rusqlite::{Connection, params_from_iter, types::Value as Cell};
use serde_json::{Map, Value, json};

use crate::error::sqlite_message;

use super::{
    CopyProgress, RecoveryError, Watch,
    cursor::{Cursor, Record},
};

/// The tables with the chats and what belongs to them.
pub(super) const CANONICAL: [&str; 7] = [
    "system_prompts",
    "sessions",
    "messages",
    "session_model_usage",
    "compression_locks",
    "gateway_routing",
    "async_delegations",
];
pub(super) const META: &str = "state_meta";
pub(super) const TOPICS: [&str; 2] = ["telegram_dm_topic_mode", "telegram_dm_topic_bindings"];
/// The gateway makes this table when it needs it, so a new file does not have it.
pub(super) const DELIVERIES: &str = "delivery_obligations";
/// What a gateway does now. A copy of a part of it could start work a second time, so the report only counts it.
pub(super) const RUNTIME: [&str; 4] = [
    "runtime_epoch",
    "session_admissions",
    "worker_executions",
    "worker_receipts",
];
/// The new file makes these entries for itself.
pub(super) const GENERATED_KEYS: [&str; 9] = [
    "fts_cjk_rebuild_high_water",
    "fts_cjk_rebuild_progress",
    "fts_cjk_stale",
    "fts_optimize_available",
    "fts_rebuild_high_water",
    "fts_rebuild_progress",
    "fts_storage_version",
    "fts_tool_full_content_high_water",
    "telegram_dm_topic_schema_version",
];

const DELIVERIES_SQL: &str = include_str!("deliveries.sql");
const TOPICS_SQL: &str = include_str!("topics.sql");

pub(super) fn all() -> impl Iterator<Item = &'static str> {
    copied().chain(RUNTIME)
}

/// The tables that go into the new file, in this order.
pub(super) fn copied() -> impl Iterator<Item = &'static str> {
    CANONICAL
        .into_iter()
        .chain([META])
        .chain(TOPICS)
        .chain([DELIVERIES])
}

pub(super) fn make_deliveries(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(DELIVERIES_SQL)
}

pub(super) fn make_topics(conn: &Connection) -> rusqlite::Result<()> {
    in_transaction(conn, || conn.execute_batch(TOPICS_SQL))
}

pub(super) fn in_transaction<T, E: From<rusqlite::Error>>(
    conn: &Connection,
    work: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let done = work().and_then(|done| {
        conn.execute_batch("COMMIT")?;
        Ok(done)
    });
    if done.is_err() {
        // Python shows the error of this statement if it fails too.
        conn.execute_batch("ROLLBACK")?;
    }
    done
}

pub(super) fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?
        .query_map([], |row| row.get(1))?
        .collect()
}

pub(super) fn count(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    conn.query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
        row.get(0)
    })
}

/// `"a", "b"` and `?, ?`.
pub(super) fn lists(columns: &[impl AsRef<str>]) -> (String, String) {
    let names: Vec<_> = columns
        .iter()
        .map(|column| format!("\"{}\"", column.as_ref()))
        .collect();
    (names.join(", "), vec!["?"; columns.len()].join(", "))
}

/// What the source has of one table.
#[derive(Debug, Default)]
pub(super) struct Inventory {
    columns: Vec<String>,
    /// `None` if nobody can count them.
    pub(super) rows: Option<i64>,
    error: Option<String>,
}

impl Inventory {
    fn of(conn: &Connection, table: &str) -> Self {
        let mut found = Self::default();
        let read = columns(conn, table).and_then(|columns| {
            let is_there = !columns.is_empty();
            found.columns = columns;
            is_there.then(|| count(conn, table)).transpose()
        });
        match read {
            Ok(rows) => found.rows = rows,
            Err(error) => found.error = Some(sqlite_message(&error)),
        }
        found
    }

    pub(super) fn is_available(&self) -> bool {
        !self.columns.is_empty()
    }

    pub(super) fn report(&self) -> Value {
        let mut report = json!({
            "available": self.is_available(), "columns": self.columns, "rows": self.rows,
        });
        if let Some(error) = &self.error {
            report["error"] = json!(error);
        }
        report
    }
}

/// What a look at the source found.
#[derive(Debug)]
pub(super) struct Inspection {
    journal: Option<String>,
    tables: Vec<(&'static str, Inventory)>,
    pub(super) errors: Vec<String>,
    warnings: Vec<String>,
}

impl Inspection {
    pub(super) fn of(conn: &Connection, watch: &Watch<'_>) -> Result<Self, RecoveryError> {
        conn.execute_batch("PRAGMA writable_schema=ON")?;
        let mut warnings = Vec::new();
        let journal = journal(conn).unwrap_or_else(|error| {
            warnings.push(format!("journal mode: {}", sqlite_message(&error)));
            None
        });
        let tables: Vec<_> = all()
            .map(|table| {
                let found = Inventory::of(conn, table);
                watch.show(None).map(|()| (table, found))
            })
            .collect::<Result<_, _>>()?;
        let mut found = Self {
            journal,
            tables,
            errors: Vec::new(),
            warnings,
        };
        for table in ["sessions", "messages"] {
            if found.rows(table).is_none() {
                let error = format!("required table {table} is not completely readable");
                found.errors.push(error);
            }
        }
        Ok(found)
    }

    pub(super) fn is_available(&self, table: &str) -> bool {
        self.table(table).is_some_and(Inventory::is_available)
    }

    pub(super) fn rows(&self, table: &str) -> Option<i64> {
        self.table(table)?.rows
    }

    fn table(&self, name: &str) -> Option<&Inventory> {
        let mut tables = self.tables.iter();
        tables.find_map(|(table, found)| (*table == name).then_some(found))
    }

    pub(super) fn report(&self) -> Map<String, Value> {
        super::paths::facts(&json!({
            "journal_mode": self.journal,
            "tables": self.tables(|_| true),
            "errors": self.errors,
            "warnings": self.warnings,
        }))
    }

    pub(super) fn runtime_tables(&self) -> Value {
        self.tables(|table| RUNTIME.contains(&table)).into()
    }

    fn tables(&self, is_shown: impl Fn(&str) -> bool) -> Map<String, Value> {
        self.tables
            .iter()
            .filter(|(table, _)| is_shown(table))
            .map(|(table, found)| ((*table).to_owned(), found.report()))
            .collect()
    }
}

pub(super) fn journal(conn: &Connection) -> rusqlite::Result<Option<String>> {
    let mode: String = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
    Ok(Some(mode.to_lowercase()))
}

/// How the copy of one table ended.
#[derive(Debug)]
pub(super) struct TableCopy {
    pub(super) status: Status,
    pub(super) copied: u64,
    pub(super) error: Option<String>,
    /// More facts for the report.
    pub(super) more: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Missing,
    Complete,
    Partial,
    Failed,
}

impl Status {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Failed => "failed",
        }
    }
}

impl TableCopy {
    pub(super) fn without_rows(status: Status, error: Option<&str>, more: &Value) -> Self {
        Self {
            status,
            copied: 0,
            error: error.map(str::to_owned),
            more: super::paths::facts(more),
        }
    }

    pub(super) fn report(&self) -> Value {
        let mut report = self.more.clone();
        report.insert("status".to_owned(), json!(self.status.name()));
        report.insert("copied_rows".to_owned(), json!(self.copied));
        if let Some(error) = &self.error {
            report.insert("error".to_owned(), json!(error));
        }
        report.into()
    }
}

/// How a copy ends if the files have no column in common.
type NoColumns = (Status, Option<&'static str>);

/// The columns that both files have, or how the copy ends without them.
pub(super) fn shared_columns(
    from: &Connection,
    to: &Connection,
    table: &str,
) -> rusqlite::Result<Result<Vec<String>, NoColumns>> {
    let there = columns(from, table)?;
    let mut shared = columns(to, table)?;
    shared.retain(|column| there.contains(column));
    Ok(if there.is_empty() {
        Err((Status::Missing, None))
    } else if shared.is_empty() {
        let error = "source and destination have no compatible columns";
        Err((Status::Failed, Some(error)))
    } else {
        Ok(shared)
    })
}

/// The statements of a plain copy.
pub(super) struct Rows<'a> {
    pub(super) table: &'static str,
    pub(super) select: &'a str,
    pub(super) values: &'a [&'a str],
    pub(super) insert: &'a str,
    pub(super) expected: Option<i64>,
}

/// Copies a table that is not damaged.
pub(super) fn copy(
    from: &Connection,
    to: &Connection,
    table: &'static str,
    rows: Option<i64>,
    watch: &Watch<'_>,
) -> Result<TableCopy, RecoveryError> {
    let columns = match shared_columns(from, to, table)? {
        Ok(columns) => columns,
        Err((status, error)) => {
            let more = json!({"source_rows": rows, "columns": []});
            return Ok(TableCopy::without_rows(status, error, &more));
        }
    };
    let (names, places) = lists(&columns);
    let rows_of = Rows {
        table,
        select: &format!("SELECT {names} FROM \"{table}\""),
        values: &[],
        insert: &format!("INSERT INTO \"{table}\" ({names}) VALUES ({places})"),
        expected: rows,
    };
    let more = json!({"source_rows": rows, "columns": columns});
    copy_rows(from, to, &rows_of, &more, watch)
}

/// The entries that only the old file needs stay there.
pub(super) fn copy_meta(
    from: &Connection,
    to: &Connection,
    rows: Option<i64>,
    watch: &Watch<'_>,
) -> Result<TableCopy, RecoveryError> {
    let places = vec!["?"; GENERATED_KEYS.len()].join(", ");
    let selected = format!("FROM state_meta WHERE key NOT IN ({places})");
    let expected = from
        .query_row(
            &format!("SELECT COUNT(*) {selected}"),
            GENERATED_KEYS,
            |row| row.get(0),
        )
        // The copy meets the same error, and names it.
        .ok();
    let rows_of = Rows {
        table: META,
        select: &format!("SELECT key, value {selected}"),
        values: &GENERATED_KEYS,
        insert: "INSERT OR REPLACE INTO state_meta(key, value) VALUES (?, ?)",
        expected,
    };
    copy_rows(from, to, &rows_of, &meta_facts(rows), watch)
}

/// How the copy of `state_meta` ends if one of the files has no usable columns. `None` if both have them.
///
/// A salvage names a table that is there but not usable as failed, because its entries are lost.
pub(super) fn meta_problem(
    from: &Connection,
    to: &Connection,
    rows: Option<i64>,
    is_salvage: bool,
) -> rusqlite::Result<Option<TableCopy>> {
    let has_both = |columns: &[String]| {
        ["key", "value"]
            .iter()
            .all(|name| columns.iter().any(|column| column == name))
    };
    let mut more = meta_facts(rows);
    if is_salvage {
        more["mode"] = json!(super::salvage::MODE);
    }
    let there = columns(from, META)?;
    let (status, error) = if !has_both(&there) {
        if is_salvage && !there.is_empty() {
            let error = format!(
                "source state_meta exists but is missing the key/value columns (found: {})",
                there.join(", ")
            );
            (Status::Failed, Some(error))
        } else {
            (Status::Missing, None)
        }
    } else if has_both(&columns(to, META)?) {
        return Ok(None);
    } else {
        let error = "destination state_meta schema is incomplete".to_owned();
        (Status::Failed, Some(error))
    };
    Ok(Some(TableCopy::without_rows(
        status,
        error.as_deref(),
        &more,
    )))
}

fn meta_facts(rows: Option<i64>) -> Value {
    json!({"source_meta_rows": rows, "columns": ["key", "value"], "excluded_keys": GENERATED_KEYS})
}

fn copy_rows(
    from: &Connection,
    to: &Connection,
    rows: &Rows<'_>,
    more: &Value,
    watch: &Watch<'_>,
) -> Result<TableCopy, RecoveryError> {
    let mut copied = 0;
    let done = copy_all(from, to, rows, &mut copied, watch);
    let part = if copied > 0 {
        Status::Partial
    } else {
        Status::Failed
    };
    let (status, error) = match done {
        Err(RecoveryError::Sqlite(error)) => (part, Some(sqlite_message(&error))),
        Err(error) => return Err(error),
        Ok(()) => match rows.expected {
            Some(expected) if i64::try_from(copied) != Ok(expected) => (
                Status::Partial,
                Some(format!("copied {copied} of {expected} readable rows")),
            ),
            _ => (Status::Complete, None),
        },
    };
    Ok(TableCopy {
        status,
        copied,
        error,
        more: super::paths::facts(more),
    })
}

fn copy_all(
    from: &Connection,
    to: &Connection,
    rows: &Rows<'_>,
    copied: &mut u64,
    watch: &Watch<'_>,
) -> Result<(), RecoveryError> {
    let mut statement = from.prepare(rows.select)?;
    let mut cursor = Cursor::new(&mut statement, params_from_iter(rows.values))?;
    loop {
        let records = cursor.take(watch.chunk)?;
        if records.is_empty() {
            return Ok(());
        }
        insert_all(to, rows.insert, &records)?;
        *copied += records.len() as u64;
        watch.show(Some(CopyProgress {
            table: rows.table,
            copied: *copied,
            total: rows.expected,
        }))?;
    }
}

pub(super) fn insert_all(
    to: &Connection,
    insert: &str,
    records: &[Record],
) -> rusqlite::Result<()> {
    in_transaction(to, || {
        let mut insert = to.prepare_cached(insert)?;
        for record in records {
            insert.execute(params_from_iter(record.iter()))?;
        }
        Ok(())
    })
}

/// Whether the new file makes the entry with this key for itself.
pub(super) fn is_generated(key: &Cell) -> bool {
    matches!(key, Cell::Text(key) if GENERATED_KEYS.contains(&key.as_str()))
}
