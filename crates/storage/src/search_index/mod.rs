//! The two search indexes over the messages: one for words, and one for parts of words.
//!
//! Triggers keep them up to date with each write. The messages are the original, so an index can always be made again.
//! While it is damaged, or while another program can still use the old one, the messages are saved without it.
//!
//! The rules and the log lines are those of `_schema.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`). Hermes can also
//! run without FTS5 and without the trigram tokenizer. The `SQLite` in this package has both.

mod form;
mod recovery;
mod retries;

use std::{path::Path, time::Duration};

use rusqlite::{Connection, OptionalExtension};
use tracing::{info, warn};

use crate::{
    StoreError,
    error::{if_it_works, sqlite_message},
    files::{
        beside,
        lock_file::{FileLock, NoLock, try_as_owner},
    },
    hermes_format::LOG,
    schema::meta,
};

use form::Form;
use retries::Retries;

const WORDS: &str = "messages_fts";
const SUBSTRINGS: &str = "messages_fts_trigram";
const WORD_TRIGGERS: [&str; 3] = [
    "messages_fts_insert",
    "messages_fts_delete",
    "messages_fts_update",
];
const SUBSTRING_TRIGGERS: [&str; 3] = [
    "messages_fts_trigram_insert",
    "messages_fts_trigram_delete",
    "messages_fts_trigram_update",
];

/// In `state_meta`: the indexes have a gap, so nobody uses them until somebody makes them again.
const STALE: &str = "fts_stale";
/// In `state_meta`: how long other programs stopped the repair.
const DEFERRAL: &str = "fts_rebuild_deferral";
/// In `state_meta`: how far a program of Hermes is with a new index.
const HIGH_WATER: &str = "fts_rebuild_high_water";
const PROGRESS: &str = "fts_rebuild_progress";
/// An older Hermes used it to index only the start of long texts.
const OLD_HIGH_WATER: &str = "fts_tool_full_content_high_water";

/// How long an open waits for another program that makes the indexes again.
const WAIT_FOR_REBUILD: Duration = Duration::from_mins(2);

/// Where the database is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place<'a> {
    pub(crate) database: &'a Path,
    pub(crate) hermes_home: Option<&'a Path>,
}

/// If the indexes of an open database are in use.
#[derive(Debug)]
pub(crate) struct SearchIndex {
    /// Indexes that are not in use have a gap, and only new ones can take their place.
    is_in_use: bool,
    retries: Retries,
    /// [`merge`](Self::merge) did its first step already.
    joins_small_parts: bool,
}

impl SearchIndex {
    /// Makes the indexes, or repairs what is missing. If that must wait, the messages are saved without them.
    pub(crate) fn prepare(conn: &Connection, place: Place<'_>) -> Result<Self, StoreError> {
        let is_stale = meta::has(conn, STALE)?;
        if is_stale {
            drop_triggers(conn)?;
        }
        let form = Form::of(conn)?;
        let repaired = drop_orphan_tables(conn)?;
        let mut index = Self {
            is_in_use: !is_stale,
            retries: Retries::default(),
            joins_small_parts: false,
        };
        if is_stale {
            index.recover(conn, place, form, WAIT_FOR_REBUILD)?;
            return Ok(index);
        }
        // This looks before it makes something. A trigger that another program sees too early would write into an index
        // that is not complete.
        let has_words = has_triggers(conn, WORD_TRIGGERS)? && !repaired.contains(&WORDS);
        let has_substrings =
            has_triggers(conn, SUBSTRING_TRIGGERS)? && !repaired.contains(&SUBSTRINGS);
        let make = || -> rusqlite::Result<()> {
            for (table, script) in [(WORDS, form.words()), (SUBSTRINGS, form.substrings())] {
                if let Err(error) = probe(conn, table)
                    && !is_missing(&error)
                {
                    return Err(error);
                }
                conn.execute_batch(script)?;
            }
            Ok(())
        };
        if has_words {
            make()?;
        }
        if !(has_words && has_substrings) {
            let Some(_lock) = lock_rebuild(place.database, WAIT_FOR_REBUILD) else {
                warn!(
                    target: LOG,
                    "Deferred startup FTS rebuild: another process holds the rebuild authority for this state.db; \
                     detaching FTS sync until the stale-index recovery path rebuilds it.",
                );
                meta::set(conn, STALE, "1")?;
                drop_triggers(conn)?;
                index.is_in_use = false;
                return Ok(index);
            };
            if !has_words {
                make()?;
            }
            conn.execute_batch(&form.fill_again())?;
        }
        Ok(index)
    }

    pub(crate) fn is_in_use(&self) -> bool {
        self.is_in_use
    }

    /// Joins parts of the indexes. Each write adds a small part, and many of them make the search slow. `SQLite` can also
    /// join all parts at once, but in a large index that stops other programs for many seconds.
    pub(crate) fn merge(&mut self, conn: &Connection) {
        const PAGES: u32 = 500;
        const STEPS: usize = 4;
        if !self.is_in_use {
            return;
        }
        let mut join = || {
            for table in [WORDS, SUBSTRINGS] {
                if probe(conn, table).is_err() {
                    continue;
                }
                if !self.joins_small_parts {
                    // Without this, `SQLite` joins only four parts or more.
                    conn.execute_batch(&format!(
                        "INSERT INTO {table}({table}, rank) VALUES('usermerge', 2)"
                    ))?;
                }
                for _ in 0..STEPS {
                    let before = conn.total_changes();
                    conn.execute(
                        &format!("INSERT INTO {table}({table}, rank) VALUES('merge', ?)"),
                        [PAGES],
                    )?;
                    // The statement itself is one change. So there was nothing to join.
                    if conn.total_changes() - before < 2 {
                        break;
                    }
                }
            }
            self.joins_small_parts = true;
            Ok(())
        };
        let joined: rusqlite::Result<()> = join();
        if let Err(error) = joined {
            let error = sqlite_message(&error);
            warn!(target: LOG, "FTS incremental merge failed after commit: {error}");
        }
    }
}

/// Whether somebody can read the table now.
fn probe(conn: &Connection, table: &str) -> rusqlite::Result<()> {
    conn.execute_batch(&format!("SELECT * FROM {table} LIMIT 0"))
}

fn is_missing(error: &rusqlite::Error) -> bool {
    sqlite_message(error)
        .to_lowercase()
        .contains("no such table")
}

fn has_triggers(conn: &Connection, names: [&str; 3]) -> rusqlite::Result<bool> {
    let count: usize = conn.query_one(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name IN (?, ?, ?)",
        names,
        |row| row.get(0),
    )?;
    Ok(count == names.len())
}

/// A trigger that stays makes the next write fail, and that write tries again.
fn drop_triggers(conn: &Connection) -> rusqlite::Result<()> {
    for trigger in [WORD_TRIGGERS, SUBSTRING_TRIGGERS].as_flattened() {
        if_it_works(conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}")))?;
    }
    Ok(())
}

/// The repair tool of `SQLite` saves the inner tables of an index, but not the index. They stop a new index. Returns the
/// indexes that had such tables.
fn drop_orphan_tables(conn: &Connection) -> rusqlite::Result<Vec<&'static str>> {
    const PARTS: [&str; 5] = ["content", "data", "docsize", "idx", "config"];
    let mut repaired = Vec::new();
    for index in [WORDS, SUBSTRINGS] {
        let is_there = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?
                 AND sql LIKE 'CREATE VIRTUAL TABLE%'",
            )?
            .exists([index])?;
        if is_there {
            continue;
        }
        let orphans: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name IN (?, ?, ?, ?, ?)",
            )?
            .query_map(PARTS.map(|part| format!("{index}_{part}")), |row| {
                row.get(0)
            })?
            .collect::<Result<_, _>>()?;
        if orphans.is_empty() {
            continue;
        }
        for table in &orphans {
            conn.execute_batch(&format!("DROP TABLE \"{table}\""))?;
        }
        warn!(
            target: LOG,
            "Dropped orphan FTS5 shadow tables of {index} ({}); the index is recreated from messages",
            orphans.join(", "),
        );
        repaired.push(index);
    }
    Ok(repaired)
}

/// Only one program at a time may make the indexes again. `None` means that this program must not do it now.
pub(crate) fn lock_rebuild(database: &Path, wait: Duration) -> Option<FileLock> {
    let path = beside(database, ".fts_rebuild.lock");
    let shown = path.display();
    match try_as_owner(&path, "FTS rebuild lock", wait) {
        Ok(lock) => return Some(lock),
        Err(NoLock::Failed) => {}
        Err(NoLock::CannotOpen(error)) => warn!(
            target: LOG,
            "Could not open FTS rebuild lock {shown} ({}) — deferring this rebuild rather than running it without \
             cross-process authority.",
            crate::hermes_format::os_error(&error, &[&path]),
        ),
        Err(NoLock::Busy(owner)) if wait.is_zero() => info!(
            target: LOG,
            "FTS rebuild lock {shown} is busy — deferring this retry (the stale-FTS breadcrumb keeps it retryable). \
             Recorded holder: {owner}.",
        ),
        Err(NoLock::Busy(owner)) => warn!(
            target: LOG,
            "FTS rebuild lock {shown} held by another process for more than {}s — deferring this rebuild to avoid racing \
             the holder (the stale-FTS breadcrumb keeps it retryable). Recorded holder: {owner}.",
            wait.as_secs(),
        ),
    }
    None
}

/// The text that made a table or a view, or nothing if there is none.
fn stored_sql(conn: &Connection, name: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare("SELECT sql FROM sqlite_master WHERE type IN ('table', 'view') AND name = ?")?
        .query_row([name], |row| row.get(0))
        .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, StoreOptions, error::is_operational};

    #[test]
    fn opening_rejects_an_invalid_fts_format() -> Result<(), Box<dyn std::error::Error>> {
        for table in [WORDS, SUBSTRINGS] {
            let home = tempfile::tempdir()?;
            let path = home.path().join("state.db");
            let open = || Store::open(&path, StoreOptions::default());
            drop(open()?);
            let conn = Connection::open(&path)?;
            assert_eq!(
                conn.execute(
                    &format!("UPDATE {table}_config SET v = 99 WHERE k = 'version'"),
                    []
                )?,
                1
            );
            drop(conn);
            let error = open().unwrap_err();
            assert_eq!(
                error.to_string(),
                "invalid fts5 file format (found 99, expected 4 or 5) - run 'rebuild'",
                "{table}"
            );
            assert!(matches!(error, StoreError::Sqlite(ref cause) if is_operational(cause)));
        }
        Ok(())
    }

    #[test]
    fn a_busy_fts_constructor_keeps_its_lock_code() -> rusqlite::Result<()> {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let writer = Connection::open(&path)?;
        writer.execute_batch(
            "PRAGMA journal_mode=DELETE; CREATE VIRTUAL TABLE messages_fts USING fts5(content)",
        )?;
        let reader = Connection::open(&path)?;
        reader.busy_timeout(Duration::ZERO)?;
        assert!(stored_sql(&reader, WORDS)?.is_some());
        writer.execute_batch("BEGIN EXCLUSIVE")?;
        let error = probe(&reader, WORDS).unwrap_err();
        assert!(matches!(StoreError::from(error), StoreError::Locked));
        writer.execute_batch("COMMIT")?;
        probe(&reader, WORDS)
    }
}
