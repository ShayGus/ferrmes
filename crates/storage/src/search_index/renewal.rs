//! Changes the indexes to their present form, step by step.
//!
//! In a large file this takes hours, so the user starts it. Each step is a short transaction, and a note in the file says
//! how far the work is. So other programs can write in between, and the work goes on after a stop. The statements are those
//! of `_maintenance.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{ops::ControlFlow, time::Duration};

use rusqlite::{Connection, OptionalExtension, Transaction, types::ValueRef};
use tracing::info;

use crate::{
    StoreError,
    error::if_it_works,
    hermes_format::{LOG, cell_to_int, for_sqlite},
    schema::{meta, raise_version},
};

use super::{
    HIGH_WATER, PROGRESS, SUBSTRINGS, WORDS, drop_triggers,
    form::{
        Form, OLD_TABLE, VERSION, VERSION_KEY, fill_between, has_old_tables, is_current,
        is_empty_by_mistake, old_tables, waits_for_user,
    },
};

/// In `state_meta`: the user can give the indexes the present form.
pub(crate) const AVAILABLE: &str = "fts_optimize_available";

/// How the work on the search indexes ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renewal {
    /// Why the work is not complete. `None` if the indexes have the present form.
    pub unfinished: Option<Unfinished>,
    pub file: FileSize,
}

/// What happened to the size of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSize {
    /// Nobody asked for a smaller file, or the work ended before.
    Same,
    Smaller,
    /// Another program uses the file. To make the file smaller would stop it for minutes.
    InUse,
    /// The log has the reason, for example a full disk.
    Failed,
}

/// How far the work on the search indexes is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenewalStep<'a> {
    Messages {
        done: u64,
        total: u64,
        /// Another program uses the file, so the work makes pauses.
        is_slow: bool,
    },
    /// The end of a table of the old form.
    OldTable {
        name: &'a str,
        /// Its place among all of them. The first one has the number 1.
        number: usize,
        count: usize,
        done: u64,
        total: u64,
        is_slow: bool,
    },
    /// The file gets smaller. Nobody can say how far this is.
    Smaller {
        elapsed: Duration,
        size: u64,
        expected_size: u64,
    },
}

/// Sees each step of the work. The work stops when the answer is [`ControlFlow::Break`].
pub type RenewalWatch<'a> = &'a (dyn Fn(RenewalStep<'_>) -> ControlFlow<()> + Sync);

/// Why the work on the search indexes is not complete. Another call goes on with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// The indexes are damaged and out of use. An open repairs them when no other program uses the file.
    OutOfUse,
    /// Some messages are not in the indexes yet.
    Messages,
    /// Some tables of the old form are still there.
    OldTables,
    /// Another program brought the old form back.
    OldForm,
    /// The one that watches the work stopped it.
    Stopped,
}

/// Whether there is something to do.
pub(crate) fn is_available(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(waits_for_user(conn)? || Leftover::find(conn)?.unfinished().is_some())
}

/// What is left to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Leftover {
    pub(crate) has_notes: bool,
    pub(crate) has_old_tables: bool,
    /// The index has no messages, but the file has some.
    pub(crate) is_empty: bool,
}

impl Leftover {
    pub(crate) fn find(conn: &Connection) -> rusqlite::Result<Self> {
        Ok(Self {
            has_notes: meta::has(conn, HIGH_WATER)?,
            has_old_tables: has_old_tables(conn)?,
            is_empty: is_empty_by_mistake(conn)?,
        })
    }

    pub(crate) fn unfinished(self) -> Option<Unfinished> {
        if self.has_notes || self.is_empty {
            Some(Unfinished::Messages)
        } else {
            self.has_old_tables.then_some(Unfinished::OldTables)
        }
    }
}

/// Repairs the notes of a change that stopped, so that no message stays out of the index.
pub(crate) fn repair_notes(tx: &Transaction<'_>) -> Result<(), StoreError> {
    if meta::has(tx, HIGH_WATER)? {
        return Ok(add_missing_progress(tx)?);
    }
    // The change of an old form makes its own notes.
    if Form::of(tx)? == Form::Current && is_empty_by_mistake(tx)? {
        meta::delete(tx, VERSION_KEY)?;
        note_start(tx)?;
    }
    Ok(())
}

/// Without the note, the next step would think that another program did the work. Nobody knows which messages are in the
/// index then, so it starts empty.
fn add_missing_progress(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    if meta::has(tx, PROGRESS)? {
        return Ok(());
    }
    let count = tx.query_one("SELECT COUNT(*) FROM messages_fts_docsize", [], |row| {
        row.get::<_, i64>(0)
    });
    if if_it_works(count)?.unwrap_or_default() > 0 {
        for index in [WORDS, SUBSTRINGS] {
            // A plain `DELETE` damages an index whose messages changed.
            if_it_works(tx.execute_batch(&format!(
                "INSERT INTO {index}({index}) VALUES('delete-all')"
            )))?;
        }
    }
    meta::set(tx, PROGRESS, "0")
}

/// All messages that are there now must go into the index. The triggers do it for later ones.
fn note_start(tx: &Transaction<'_>) -> Result<(), StoreError> {
    // The id is a text in a file from an even older form.
    let last: String = tx.query_one(
        "SELECT CAST(COALESCE(MAX(id), 0) AS TEXT) FROM messages",
        [],
        |row| row.get(0),
    )?;
    cell_to_int(ValueRef::Text(last.as_bytes()))?;
    meta::set(tx, HIGH_WATER, &last)?;
    meta::set(tx, PROGRESS, "0")?;
    Ok(())
}

/// Whether the work must start with [`put_aside`]. If not, it goes on where it stopped.
pub(crate) fn must_put_aside(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(waits_for_user(conn)? && meta::value(conn, HIGH_WATER)?.is_none())
}

/// Whether the work stopped between [`put_aside`] and [`make_tables`].
pub(crate) fn can_lack_tables(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(meta::value(conn, HIGH_WATER)?.is_some() && !waits_for_user(conn)?)
}

/// Gives the tables of the old indexes other names. The notes are in the same transaction, so a stop after it loses
/// nothing.
pub(crate) fn put_aside(tx: &Transaction<'_>) -> Result<(), StoreError> {
    drop_triggers(tx)?;
    tx.execute_batch("DROP VIEW IF EXISTS messages_fts_trigram_src")?;
    let has_index = tx
        .prepare(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name IN ('messages_fts', 'messages_fts_trigram')
             AND sql LIKE 'CREATE VIRTUAL TABLE%'",
        )?
        .exists([])?;
    if has_index {
        // `DROP TABLE` would need minutes in a large file.
        tx.execute_batch(
            "PRAGMA writable_schema=ON;
             DELETE FROM sqlite_master WHERE type = 'table' AND name IN ('messages_fts', 'messages_fts_trigram')
                 AND sql LIKE 'CREATE VIRTUAL TABLE%';
             PRAGMA writable_schema=RESET;",
        )?;
        let tables = tx
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'messages_fts_%'")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        for table in tables {
            tx.execute_batch(&format!(
                "ALTER TABLE \"{table}\" RENAME TO \"{OLD_TABLE}{table}\""
            ))?;
        }
    }
    note_start(tx)?;
    meta::delete(tx, AVAILABLE)?;
    Ok(())
}

pub(crate) fn make_tables(conn: &Connection) -> rusqlite::Result<()> {
    Form::Current.make(conn)
}

/// What a step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// There is more to do.
    More,
    /// Nothing. The next step starts with another table, and the rows of two tables can need very different times.
    NewTable,
    Done,
}

/// The last message that [`add_messages`] must add. `None` if there is nothing to do.
pub(crate) fn last_message(conn: &Connection) -> Result<Option<i128>, StoreError> {
    let last = meta::value(conn, HIGH_WATER)?;
    last.map(|last| cell_to_int((&last).into())).transpose()
}

/// Puts the next messages into the indexes. The note about the progress is in the same transaction.
pub(crate) fn add_messages(
    tx: &Transaction<'_>,
    last: i128,
    rows: i64,
) -> Result<Step, StoreError> {
    let Some(done) = meta::integer(tx, PROGRESS)? else {
        return Ok(Step::Done);
    };
    if done >= last {
        return Ok(Step::Done);
    }
    // The next messages, and not the next numbers: a deleted chat leaves a gap.
    let upper = tx
        .prepare_cached(
            "SELECT id FROM messages WHERE id > ? AND id <= ? ORDER BY id LIMIT 1 OFFSET ?",
        )?
        .query_row((for_sqlite(done)?, for_sqlite(last)?, rows - 1), |row| {
            Ok(cell_to_int(row.get_ref(0)?))
        })
        .optional()?
        .transpose()?
        .unwrap_or(last);
    for index in [WORDS, SUBSTRINGS] {
        tx.prepare_cached(&fill_between(index))?
            .execute((for_sqlite(done)?, for_sqlite(upper)?))?;
    }
    tx.prepare_cached("UPDATE state_meta SET value = ? WHERE key = ?")?
        .execute((upper.to_string(), PROGRESS))?;
    Ok(if upper < last { Step::More } else { Step::Done })
}

/// Whether all messages of [`note_start`] are in the indexes, so that the notes can go away.
pub(crate) fn has_all_messages(conn: &Connection) -> Result<bool, StoreError> {
    let Some(last) = last_message(conn)? else {
        return Ok(false);
    };
    let done = meta::integer(conn, PROGRESS)?.unwrap_or_default();
    Ok(last <= 0 || done >= last)
}

/// Adds the messages that a program saved at the moment when the work started, and deletes the notes.
pub(crate) fn finish_messages(tx: &Transaction<'_>) -> Result<(), StoreError> {
    const NEAR: i128 = 1000;
    if let Some(last) = meta::integer(tx, HIGH_WATER)? {
        let first = for_sqlite(last.saturating_sub(NEAR))?;
        let last = for_sqlite(last.saturating_add(NEAR))?;
        for index in [WORDS, SUBSTRINGS] {
            tx.execute(
                &format!(
                    "{} AND NOT EXISTS (SELECT 1 FROM {index}_docsize d WHERE d.id = m.id)",
                    fill_between(index),
                ),
                (first, last),
            )?;
        }
    }
    meta::delete(tx, HIGH_WATER)?;
    meta::delete(tx, PROGRESS)?;
    Ok(())
}

/// The next table of the old form.
pub(crate) fn next_old_table(conn: &Connection) -> rusqlite::Result<Option<String>> {
    Ok(old_tables(conn)?.into_iter().next())
}

/// Looks at the note about the table. If it is damaged, all rows stay, also if the work does not need the note.
pub(crate) fn check_place(conn: &Connection, table: &str) -> Result<(), StoreError> {
    meta::integer(conn, &place_note(table)).map(|_| ())
}

/// The place of the next table among those that are left, and the number of its rows that are left.
pub(crate) fn count_old_rows(conn: &Connection, table: &str) -> Result<(usize, u64), StoreError> {
    let tables = old_tables(conn)?.len();
    let rows: i64 = match meta::integer(conn, &place_note(table))? {
        Some(place) => conn.query_one(
            &format!("SELECT COUNT(*) FROM \"{table}\" WHERE rowid > ?"),
            [for_sqlite(place)?],
            |row| row.get(0),
        )?,
        None => conn.query_one(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
            row.get(0)
        })?,
    };
    Ok((tables, rows.unsigned_abs()))
}

/// How many messages must go into the indexes, and how many of them are in there.
pub(crate) fn count_messages(conn: &Connection) -> Result<Option<(u64, u64)>, StoreError> {
    let Some(last) = last_message(conn)?.filter(|last| *last > 0) else {
        return Ok(None);
    };
    let place = meta::integer(conn, PROGRESS)?.unwrap_or_default();
    // The plus keeps `SQLite` from the table itself, which has many more pages than an index.
    let (total, done): (i64, i64) = conn.query_one(
        "SELECT COUNT(*), COALESCE(SUM(id <= ?), 0) FROM messages WHERE +id <= ?",
        (for_sqlite(place)?, for_sqlite(last)?),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(Some((done.unsigned_abs(), total.unsigned_abs())))
}

/// Deletes the next rows of a table of the old form, and an empty table itself. Returns the number of deleted rows.
pub(crate) fn remove_old_rows(
    tx: &Transaction<'_>,
    table: &str,
    rows: i64,
) -> Result<usize, StoreError> {
    let keys: Vec<(String, String)> = tx
        .prepare("SELECT name, type FROM pragma_table_info(?) WHERE pk > 0 ORDER BY cid")?
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let (deleted, is_empty) = if let [(key, kind)] = keys.as_slice()
        && kind.eq_ignore_ascii_case("INTEGER")
    {
        remove_in_order(tx, table, key, rows)?
    } else {
        // These tables are small, so it does not count that each step starts at the beginning.
        let names = keys.iter().map(|(name, _)| format!("\"{name}\""));
        let key = if keys.is_empty() {
            "rowid".to_owned()
        } else {
            names.collect::<Vec<_>>().join(", ")
        };
        let deleted = tx.execute(
            &format!(
                "DELETE FROM \"{table}\" WHERE ({key}) IN (SELECT {key} FROM \"{table}\" LIMIT ?)"
            ),
            [rows],
        )?;
        (deleted, deleted == 0)
    };
    if is_empty {
        tx.execute_batch(&format!("DROP TABLE IF EXISTS \"{table}\""))?;
        info!(target: LOG, "Old FTS shadow table {table} torn down.");
    }
    Ok(deleted)
}

fn place_note(table: &str) -> String {
    format!("fts_teardown_{table}_progress")
}

/// A note says where the last step ended. So a step does not read the empty start of the table again. Also returns
/// whether nothing is left.
fn remove_in_order(
    tx: &Transaction<'_>,
    table: &str,
    key: &str,
    rows: i64,
) -> Result<(usize, bool), StoreError> {
    let note = place_note(table);
    let start = for_sqlite(meta::integer(tx, &note)?.unwrap_or_default())?;
    let end = tx
        .query_row(
            &format!(
                "SELECT \"{key}\" FROM \"{table}\" WHERE \"{key}\" > ? ORDER BY \"{key}\" LIMIT 1 OFFSET ?"
            ),
            (start, rows - 1),
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    let end = match end {
        Some(end) => Some(end),
        None => tx.query_one(
            &format!("SELECT MAX(\"{key}\") FROM \"{table}\" WHERE \"{key}\" > ?"),
            [start],
            |row| row.get(0),
        )?,
    };
    let Some(end) = end else {
        meta::delete(tx, &note)?;
        return Ok((0, true));
    };
    let deleted = tx.execute(
        &format!("DELETE FROM \"{table}\" WHERE \"{key}\" > ? AND \"{key}\" <= ?"),
        (start, end),
    )?;
    meta::set(tx, &note, &end.to_string())?;
    Ok((deleted, false))
}

/// Writes that the indexes have the present form, if this is true. The index of a newer Hermes keeps its version.
pub(crate) fn settle(tx: &Transaction<'_>) -> rusqlite::Result<Option<Unfinished>> {
    if let Some(unfinished) = Leftover::find(tx)?.unfinished() {
        return Ok(Some(unfinished));
    }
    let is_current = is_current(tx)?;
    if !is_current && waits_for_user(tx)? {
        return Ok(Some(Unfinished::OldForm));
    }
    if is_current {
        meta::set(tx, VERSION_KEY, VERSION)?;
    }
    meta::delete(tx, AVAILABLE)?;
    raise_version(tx)?;
    Ok(None)
}

/// How many rows a step takes, so that it needs about the wanted time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowsPerStep(i64);

impl RowsPerStep {
    /// A step while nobody else has the file open, and one that lets others write in between.
    pub(crate) const ALONE: Duration = Duration::from_millis(250);
    pub(crate) const SHARED: Duration = Duration::from_millis(50);

    pub(crate) fn start() -> Self {
        Self(500)
    }

    pub(crate) fn count(self) -> i64 {
        self.0
    }

    /// One slow step can have another reason, so the number changes slowly.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the number is between 50 and 100,000"
    )]
    pub(crate) fn adapt(&mut self, needed: Duration, wanted: Duration) {
        let factor = wanted.as_secs_f64() / needed.as_secs_f64().max(1e-4);
        let rows = self.0 as f64 * factor.clamp(0.5, 2.0);
        self.0 = (rows as i64).clamp(50, 100_000);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Store, StoreOptions};

    use super::*;

    /// The numbers have gaps, because somebody deleted a chat.
    const NUMBERS: &str = "(1), (2), (5), (6), (9)";

    fn number(conn: &Connection, sql: &str) -> i64 {
        conn.query_one(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn each_step_adds_the_next_messages() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        drop(Store::open(&path, StoreOptions::default())?);
        let mut conn = Connection::open(&path)?;
        let tx = conn.transaction()?;
        tx.execute_batch(&format!(
            "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 1);
             WITH n(i) AS (VALUES {NUMBERS})
             INSERT INTO messages (id, session_id, role, content, timestamp) SELECT i, 's', 'user', 'text', 1 FROM n;
             INSERT INTO messages_fts(messages_fts) VALUES('delete-all');
             INSERT INTO messages_fts_trigram(messages_fts_trigram) VALUES('delete-all')"
        ))?;
        assert_eq!(last_message(&tx)?, None);
        note_start(&tx)?;
        let last = last_message(&tx)?.unwrap();
        assert_eq!(last, 9);
        for (step, place, count) in [(Step::More, 2, 2), (Step::More, 6, 4), (Step::Done, 9, 5)] {
            assert!(!has_all_messages(&tx)?);
            assert_eq!(add_messages(&tx, last, 2)?, step);
            assert_eq!(meta::integer(&tx, PROGRESS)?, Some(place));
            for index in [WORDS, SUBSTRINGS] {
                let sql = format!("SELECT COUNT(*) FROM {index}_docsize");
                assert_eq!(number(&tx, &sql), count, "{index}");
            }
        }
        assert!(has_all_messages(&tx)?);
        assert_eq!(add_messages(&tx, last, 2)?, Step::Done);
        Ok(())
    }

    /// Only a program that saved a message at the start can have one that is not in the index. So its number is near.
    #[test]
    fn the_end_adds_the_messages_near_the_start() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        drop(Store::open(&path, StoreOptions::default())?);
        let mut conn = Connection::open(&path)?;
        let tx = conn.transaction()?;
        tx.execute_batch(
            "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 1);
             WITH n(i) AS (VALUES (1000), (1001), (2000), (3000), (3001))
             INSERT INTO messages (id, session_id, role, content, timestamp) SELECT i, 's', 'user', 'text', 1 FROM n;
             INSERT INTO messages_fts(messages_fts) VALUES('delete-all');
             INSERT INTO messages_fts_trigram(messages_fts_trigram) VALUES('delete-all');
             INSERT INTO messages_fts(rowid, content) VALUES (2000, 'text')",
        )?;
        meta::set(&tx, HIGH_WATER, "2000")?;
        meta::set(&tx, PROGRESS, "2000")?;
        finish_messages(&tx)?;
        for index in [WORDS, SUBSTRINGS] {
            let found = tx
                .prepare(&format!(
                    "SELECT rowid FROM {index} WHERE {index} MATCH 'text' ORDER BY rowid"
                ))?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<i64>>>()?;
            assert_eq!(found, [1001, 2000, 3000], "{index}");
        }
        assert!(!meta::has(&tx, HIGH_WATER)? && !meta::has(&tx, PROGRESS)?);
        Ok(())
    }

    #[test]
    fn each_step_deletes_the_next_old_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut conn = Connection::open_in_memory()?;
        let tx = conn.transaction()?;
        tx.execute_batch("CREATE TABLE state_meta (key TEXT PRIMARY KEY, value TEXT)")?;
        for (key, places) in [
            ("i INTEGER PRIMARY KEY", [Some(2), Some(6), Some(9)]),
            ("i TEXT PRIMARY KEY", [None; 3]),
            ("i", [None; 3]),
        ] {
            tx.execute_batch(&format!(
                "CREATE TABLE fts_v22_trash_x ({key}); INSERT INTO fts_v22_trash_x VALUES {NUMBERS}"
            ))?;
            let table = next_old_table(&tx)?.unwrap();
            for (place, left) in places.into_iter().zip([3, 1, 0]) {
                remove_old_rows(&tx, &table, 2)?;
                assert_eq!(
                    number(&tx, "SELECT COUNT(*) FROM fts_v22_trash_x"),
                    left,
                    "{key}"
                );
                assert_eq!(
                    meta::integer(&tx, "fts_teardown_fts_v22_trash_x_progress")?,
                    place
                );
            }
            remove_old_rows(&tx, &table, 2)?;
            assert_eq!(next_old_table(&tx)?, None);
            assert_eq!(number(&tx, "SELECT COUNT(*) FROM state_meta"), 0);
        }
        Ok(())
    }

    /// Between the last step and the end, another program can change the indexes.
    #[test]
    fn only_the_present_form_gets_its_version() -> Result<(), Box<dyn std::error::Error>> {
        for (form, end, version) in [
            (None, None, VERSION),
            (Some("content"), Some(Unfinished::OldForm), "0"),
            (Some("content, tool_name, more"), None, "0"),
        ] {
            let home = tempfile::tempdir()?;
            let path = home.path().join("state.db");
            drop(Store::open(&path, StoreOptions::default())?);
            let mut conn = Connection::open(&path)?;
            if let Some(columns) = form {
                conn.execute_batch(&format!(
                    "DROP TABLE messages_fts; CREATE VIRTUAL TABLE messages_fts USING fts5({columns})"
                ))?;
            }
            meta::set(&conn, VERSION_KEY, "0")?;
            meta::set(&conn, AVAILABLE, "1")?;
            let tx = conn.transaction()?;
            assert_eq!(settle(&tx)?, end, "{form:?}");
            assert_eq!(meta::get(&tx, VERSION_KEY)?.as_deref(), Some(version));
            assert_eq!(meta::has(&tx, AVAILABLE)?, end.is_some());
            for (work, end) in [
                (
                    "CREATE TABLE fts_v22_trash_x (i)",
                    Some(Unfinished::OldTables),
                ),
                (
                    "INSERT INTO state_meta VALUES ('fts_rebuild_high_water', '1')",
                    Some(Unfinished::Messages),
                ),
            ] {
                tx.execute_batch(work)?;
                meta::set(&tx, VERSION_KEY, "0")?;
                assert_eq!(settle(&tx)?, end, "{form:?}");
                assert_eq!(meta::get(&tx, VERSION_KEY)?.as_deref(), Some("0"));
            }
        }
        Ok(())
    }

    #[test]
    fn a_slow_step_makes_the_next_one_smaller() {
        let mut rows = RowsPerStep::start();
        let mut next = |needed, wanted| {
            rows.adapt(Duration::from_millis(needed), wanted);
            rows.count()
        };
        assert_eq!(next(1, RowsPerStep::ALONE), 1000);
        assert_eq!(next(200, RowsPerStep::ALONE), 1250);
        assert_eq!(next(60_000, RowsPerStep::ALONE), 625);
        assert_eq!(next(100, RowsPerStep::SHARED), 312);
        for _ in 0..9 {
            next(60_000, RowsPerStep::SHARED);
        }
        assert_eq!(next(60_000, RowsPerStep::SHARED), 50);
        for _ in 0..19 {
            next(0, RowsPerStep::ALONE);
        }
        assert_eq!(next(0, RowsPerStep::ALONE), 100_000);
    }
}
