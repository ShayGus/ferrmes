//! The two search indexes over the messages: one for words, and one for parts of words.
//!
//! Triggers keep them up to date with each write. The messages are the original, so an index can always be made again.
//! While it is damaged, or while another program can still use the old one, the messages are saved without it.
//!
//! The rules and the log lines are those of `_schema.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`). Hermes can also
//! run without FTS5 and without the trigram tokenizer. The `SQLite` in this package has both.

mod form;
mod realign;
mod recovery;
pub(crate) mod renewal;
mod retired;
mod retries;
mod triggers;

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use rusqlite::{
    Connection, OptionalExtension, params_from_iter,
    types::{Value, ValueRef},
};
use tracing::{info, warn};

use crate::{
    error::{if_it_works, is_operational, sqlite_message},
    files::{
        beside,
        lock_file::{FileLock, NoLock, try_as_owner},
    },
    hermes_format::{LOG, show_path, utf8_error},
    schema::{marks, meta},
};

pub(crate) use form::{VERSION as INDEX_VERSION, VERSION_KEY, has_old_tables, waits_for_user};
pub(crate) use retired::{has_retired, remove_retired};

use form::Form;
use retries::Retries;

pub(crate) const WORDS: &str = "messages_fts";
pub(crate) const SUBSTRINGS: &str = "messages_fts_trigram";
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
pub(crate) const STALE: &str = "fts_stale";
/// In `state_meta`: how long other programs stopped the repair.
pub(crate) const DEFERRAL: &str = "fts_rebuild_deferral";
/// In `state_meta`: how far a program of Hermes is with a new index.
pub(crate) const HIGH_WATER: &str = "fts_rebuild_high_water";
pub(crate) const PROGRESS: &str = "fts_rebuild_progress";
/// An older Hermes used it to index only the start of long texts.
const OLD_HIGH_WATER: &str = "fts_tool_full_content_high_water";

/// The endings of the names of the tables in which `SQLite` keeps an index.
const INNER_TABLES: [&str; 5] = ["content", "data", "docsize", "idx", "config"];

/// How long an open waits for another program that makes the indexes again.
const WAIT_FOR_REBUILD: Duration = Duration::from_mins(2);

/// Where the database is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place<'a> {
    pub(crate) database: &'a Path,
    pub(crate) hermes_home: Option<&'a Path>,
}

/// Which indexes a search can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Usable {
    /// The file has no indexes, and nobody makes them for a store that only reads.
    Nothing,
    Words,
    WordsAndSubstrings,
    /// The indexes have a gap, so a search reads the messages.
    OutOfUse,
}

impl Usable {
    fn with_substrings(has_substrings: bool) -> Self {
        if has_substrings {
            Self::WordsAndSubstrings
        } else {
            Self::Words
        }
    }

    pub(crate) fn has_words(self) -> bool {
        matches!(self, Self::Words | Self::WordsAndSubstrings)
    }
}

/// The searches of a store look at it while another thread writes.
#[derive(Clone, Debug)]
pub(crate) struct SharedUsable(Arc<Mutex<Usable>>);

impl SharedUsable {
    pub(crate) fn new(usable: Usable) -> Self {
        Self(Arc::new(Mutex::new(usable)))
    }

    pub(crate) fn get(&self) -> Usable {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set(&self, usable: Usable) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = usable;
    }
}

/// If the indexes of an open database are in use.
#[derive(Debug)]
pub(crate) struct SearchIndex {
    /// Indexes that are not in use have a gap, and only new ones can take their place.
    usable: SharedUsable,
    retries: Retries,
    /// [`merge`](Self::merge) did its first step already.
    joins_small_parts: bool,
}

impl SearchIndex {
    /// Looks if the indexes are in use. If not, their triggers stop now, so that no later step writes into them.
    pub(crate) fn look(conn: &Connection) -> rusqlite::Result<Self> {
        let is_stale = meta::has(conn, STALE)?;
        if is_stale {
            drop_triggers(conn)?;
        }
        let usable = if is_stale {
            Usable::OutOfUse
        } else {
            Usable::WordsAndSubstrings
        };
        Ok(Self {
            usable: SharedUsable::new(usable),
            retries: Retries::default(),
            joins_small_parts: false,
        })
    }

    /// Makes the indexes, or repairs what is missing. If that must wait, the messages are saved without them.
    pub(crate) fn prepare(&mut self, conn: &Connection, place: Place<'_>) -> rusqlite::Result<()> {
        let form = Form::of(conn)?;
        let repaired = drop_orphan_tables(conn)?;
        if self.is_in_use() && form == Form::Current {
            self.realign(conn, place)?;
        }
        if self.is_in_use() {
            self.complete(conn, place, form, &repaired)?;
        } else {
            self.recover(conn, place, form, WAIT_FOR_REBUILD)?;
        }
        if self.is_in_use() {
            triggers::narrow(conn)?;
        }
        Ok(())
    }

    fn complete(
        &mut self,
        conn: &Connection,
        place: Place<'_>,
        form: Form,
        repaired: &[&str],
    ) -> rusqlite::Result<()> {
        // This looks before it makes something. A trigger that another program sees too early would write into an index
        // that is not complete.
        let has_words = has_triggers(conn, WORD_TRIGGERS)? && !repaired.contains(&WORDS);
        let has_substrings =
            has_triggers(conn, SUBSTRING_TRIGGERS)? && !repaired.contains(&SUBSTRINGS);
        if has_words {
            form.make(conn)?;
            if has_substrings {
                return Ok(());
            }
        }
        self.fill_alone(conn, place, || {
            if !has_words {
                form.make(conn)?;
            }
            conn.execute_batch(&form.fill_again())
        })
    }

    /// Before version 29 of the tables, the substring index had the chats of timed jobs, and before version 30 those of
    /// helpers. The index is large, and nobody looks for parts of words there.
    pub(crate) fn leave_out_jobs(
        &mut self,
        conn: &Connection,
        place: Place<'_>,
    ) -> rusqlite::Result<()> {
        if Form::of(conn)? == Form::Old || form::has_calls_in_substrings(conn)? {
            // The user changes these forms.
            return Ok(());
        }
        match probe(conn, SUBSTRINGS) {
            Err(error) if is_missing(&error) => return Ok(()),
            result => result?,
        }
        for trigger in SUBSTRING_TRIGGERS {
            conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}"))?;
        }
        conn.execute_batch("DROP VIEW IF EXISTS messages_fts_trigram_src")?;
        conn.execute_batch(form::CURRENT_SUBSTRINGS)?;
        // Also if the view was right already: a program can have ended before it filled the index.
        self.fill_alone(conn, place, || {
            conn.execute_batch(&Form::Current.fill(SUBSTRINGS))
        })
    }

    /// Fills an index while no other program does the same. If another one needs too long, the indexes go out of use.
    fn fill_alone(
        &mut self,
        conn: &Connection,
        place: Place<'_>,
        fill: impl FnOnce() -> rusqlite::Result<()>,
    ) -> rusqlite::Result<()> {
        if let Some(_lock) = lock_rebuild(place.database, WAIT_FOR_REBUILD) {
            return fill();
        }
        warn!(
            target: LOG,
            "Deferred startup FTS rebuild: another process holds the rebuild authority for this state.db; detaching FTS \
             sync until the stale-index recovery path rebuilds it.",
        );
        meta::set(conn, STALE, "1")?;
        drop_triggers(conn)?;
        self.usable.set(Usable::OutOfUse);
        Ok(())
    }

    pub(crate) fn is_in_use(&self) -> bool {
        self.usable.get().has_words()
    }

    pub(crate) fn usable(&self) -> SharedUsable {
        self.usable.clone()
    }

    /// The new form always has both indexes.
    pub(crate) fn note_new_tables(&self) {
        if self.is_in_use() {
            self.usable.set(Usable::WordsAndSubstrings);
        }
    }

    /// Joins parts of the indexes. Each write adds a small part, and many of them make the search slow. `SQLite` can also
    /// join all parts at once, but in a large index that stops other programs for many seconds.
    pub(crate) fn merge(&mut self, conn: &Connection) {
        const PAGES: u32 = 500;
        const STEPS: usize = 4;
        if !self.is_in_use() {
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

/// Adds the messages of these chats to the substring index. The triggers left them out while the chats had the mark of a
/// helper.
pub(crate) fn index_shown_chats(conn: &Connection, chats: &[Value]) -> rusqlite::Result<()> {
    if Form::of(conn)? == Form::Old {
        return Ok(());
    }
    match probe(conn, SUBSTRINGS) {
        Err(error) if is_missing(&error) => return Ok(()),
        result => result?,
    }
    let marks = vec!["?"; chats.len()].join(", ");
    conn.execute(
        &format!(
            "INSERT INTO {SUBSTRINGS}(rowid, content, tool_name)
             SELECT m.id, m.content, m.tool_name FROM messages m JOIN sessions s ON s.id = m.session_id
             WHERE m.session_id IN ({marks}) AND m.role <> 'tool' AND s.source NOT IN ('cron', 'subagent') AND {} IS NULL
                 AND (m.id > COALESCE((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = '{HIGH_WATER}'), -1)
                     OR m.id <= COALESCE((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = '{PROGRESS}'), -1))
                 AND NOT EXISTS (SELECT 1 FROM {SUBSTRINGS}_docsize d WHERE d.id = m.id)",
            marks::mark("s", marks::DELEGATE_FROM),
        ),
        params_from_iter(chats),
    )?;
    Ok(())
}

/// Looks at the indexes of a file that somebody only reads. A file without them is fine, but not one with a damaged list
/// of tables.
///
/// The first index that does not work ends the look. The order of the questions is that of `_fts_table_probe` in Hermes,
/// because one text can fit more than one of them.
pub(crate) fn check(conn: &Connection, database: &Path) -> rusqlite::Result<Usable> {
    for (table, without) in [(WORDS, Usable::Nothing), (SUBSTRINGS, Usable::Words)] {
        let Err(error) = probe(conn, table) else {
            continue;
        };
        let message = sqlite_message(&error);
        let text = message.to_lowercase();
        // Python has an error of its own for a text with other bytes, and then Hermes opens the file without the search.
        let problem = match problem_of_bytes(conn, table, &message)? {
            Some(problem) => problem,
            None if !is_operational(&error) => return Err(error),
            None if text.contains("no such tokenizer: trigram") => {
                info!(
                    target: LOG,
                    "SQLite trigram tokenizer unavailable for {} (requires SQLite >= 3.34, this build is {}); \
                     CJK/substring search will fall back to LIKE: {message}",
                    show_path(database),
                    rusqlite::version(),
                );
                return Ok(without);
            }
            None if text.contains("no such module") && text.contains("fts5") => {
                warn!(
                    target: LOG,
                    "SQLite FTS5 unavailable for {}; full-text session search disabled. Run `hermes update` to rebuild the \
                     venv with a current Python (managed uv guarantees FTS5). (underlying error: {message})",
                    show_path(database),
                );
                return Ok(without);
            }
            None if is_missing(&error) => return Ok(without),
            None if text.contains("decode to utf-8") => message,
            None => return Err(error),
        };
        warn!(
            target: LOG,
            "{table} probe encountered invalid UTF-8 in FTS content; search may return incomplete results until FTS is \
             rebuilt: {problem}",
        );
        return Ok(without);
    }
    Ok(Usable::WordsAndSubstrings)
}

/// What Python says about the text of this error if its bytes are no UTF-8. `rusqlite` puts U+FFFD in their place, but a
/// name can also have this sign itself.
fn problem_of_bytes(
    conn: &Connection,
    table: &str,
    message: &str,
) -> rusqlite::Result<Option<String>> {
    if !message.contains(char::REPLACEMENT_CHARACTER) {
        return Ok(None);
    }
    // With this setting, `SQLite` reads the rows of a damaged list too. It changes nothing in the file.
    conn.pragma_update(None, "writable_schema", true)?;
    let bytes = bytes_of_message(conn, table);
    conn.pragma_update(None, "writable_schema", false)?;
    let bytes = bytes?.filter(|bytes| String::from_utf8_lossy(bytes) == message);
    Ok(bytes.and_then(|bytes| Some(utf8_error(&bytes, str::from_utf8(&bytes).err()?))))
}

/// The bytes of the text that `SQLite` has for a look at this table. A copy of the list of tables gives the same text, and
/// there each broken byte has a sign of its own. The same bytes always have the same signs, so equal names stay equal. A
/// name can have such a sign itself, and then its bytes count as broken too.
fn bytes_of_message(conn: &Connection, table: &str) -> rusqlite::Result<Option<Vec<u8>>> {
    // The sign for the byte 0. These signs have no meaning of their own. As all signs outside of ASCII, they are a part of
    // a name for `SQLite`.
    const FIRST: u32 = 0x10_0000;
    let byte_of = |sign: char| u8::try_from(u32::from(sign).checked_sub(FIRST)?).ok();
    let signs_of = |bytes: &[u8]| -> String {
        let signs = bytes.iter().map(|byte| FIRST + u32::from(*byte));
        signs.filter_map(char::from_u32).collect()
    };
    let marked = |bytes: &[u8]| {
        let mut text = String::new();
        for chunk in bytes.utf8_chunks() {
            for sign in chunk.valid().chars() {
                match byte_of(sign) {
                    Some(_) => text += &signs_of(sign.encode_utf8(&mut [0; 4]).as_bytes()),
                    None => text.push(sign),
                }
            }
            text += &signs_of(chunk.invalid());
        }
        Value::Text(text)
    };
    let pages: i64 = conn.pragma_query_value(None, "page_count", |row| row.get(0))?;
    let mut copied = Vec::new();
    let mut page_of_copy = HashMap::new();
    let mut statement = conn.prepare("SELECT * FROM sqlite_master")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let mut values = [const { Value::Null }; 5];
        for (index, value) in values.iter_mut().enumerate() {
            *value = match row.get_ref(index)? {
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => marked(bytes),
                other => other.try_into()?,
            };
        }
        if let Value::Integer(page @ 2..) = &mut values[3]
            && *page <= pages
        {
            let next = page_of_copy.len() + 2;
            *page = i64::try_from(*page_of_copy.entry(*page).or_insert(next)).unwrap_or(i64::MAX);
        }
        copied.push(values);
    }
    let copy = Connection::open_in_memory()?;
    // `SQLite` refuses a table whose page is not there, so the copy has as many pages. Each empty table makes one.
    for page in page_of_copy.values() {
        copy.execute_batch(&format!("CREATE TABLE page_{page}(x)"))?;
    }
    copy.pragma_update(None, "writable_schema", true)?;
    copy.execute("DELETE FROM sqlite_master", [])?;
    for values in copied {
        copy.execute("INSERT INTO sqlite_master VALUES (?, ?, ?, ?, ?)", values)?;
    }
    // `SQLite` reads the list again after this.
    copy.execute_batch("PRAGMA writable_schema = RESET")?;
    let Err(error) = probe(&copy, table) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    for sign in sqlite_message(&error).chars() {
        match byte_of(sign) {
            Some(byte) => bytes.push(byte),
            None => bytes.extend_from_slice(sign.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    Ok(Some(bytes))
}

/// Whether somebody can read the table now.
pub(crate) fn probe(conn: &Connection, table: &str) -> rusqlite::Result<()> {
    conn.execute_batch(&format!("SELECT * FROM {table} LIMIT 0"))
}

/// The text about a damaged list of tables has a name from the file, which can be anything.
fn is_missing(error: &rusqlite::Error) -> bool {
    is_operational(error)
        && sqlite_message(error)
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
            .query_map(INNER_TABLES.map(|part| format!("{index}_{part}")), |row| {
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
    let shown = show_path(&path);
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
    use crate::{
        ReadOptions, Reader, Store, StoreError, StoreOptions,
        error::is_operational,
        testing::{Log, is_alone},
    };

    #[test]
    fn opening_rejects_an_invalid_fts_format() -> Result<(), Box<dyn std::error::Error>> {
        if !is_alone("search_index::tests::opening_rejects_an_invalid_fts_format") {
            return Ok(());
        }
        for table in [WORDS, SUBSTRINGS] {
            let home = tempfile::tempdir()?;
            let path = home.path().join("state.db");
            let open = || Store::open_alone(&path, StoreOptions::default());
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

    /// The old name of an entry, its new name and text, and what Hermes says: the broken byte, or the error.
    type DamagedList<'a> = (&'a str, &'a [u8], &'a [u8], Result<&'a str, &'a str>);

    const DAMAGED_LISTS: &[DamagedList<'_>] = &[
        (
            SUBSTRINGS,
            b"tbl_\x81\x82",
            b"CREATE GARBAGE \x81\x82",
            Ok("byte 0x81 in position 31: invalid start byte"),
        ),
        (
            SUBSTRINGS,
            b"no such table \x81",
            b"CREATE GARBAGE x",
            Ok("byte 0x81 in position 41: invalid start byte"),
        ),
        (
            SUBSTRINGS,
            b"tbl",
            b"CREATE \x81\x82 x",
            Ok("byte 0x81 in position 40: invalid start byte"),
        ),
        (
            SUBSTRINGS,
            b"tbl",
            b"CREATE \xef\xbf\xbd\xe2\x82 x",
            Ok("bytes in position 43-44: invalid continuation byte"),
        ),
        (
            SUBSTRINGS,
            b"tbl_\xef\xbf\xbd",
            b"CREATE GARBAGE x",
            Err("malformed database schema (tbl_\u{fffd}) - near \"GARBAGE\": syntax error"),
        ),
        (
            SUBSTRINGS,
            b"tbl_\xef\xbf\xbd",
            b"CREATE GARBAGE \x81",
            Err("malformed database schema (tbl_\u{fffd}) - near \"GARBAGE\": syntax error"),
        ),
        (
            SUBSTRINGS,
            b"tbl",
            b"CREATE GARBAGE \x81",
            Err("malformed database schema (tbl) - near \"GARBAGE\": syntax error"),
        ),
        (
            SUBSTRINGS,
            b"tbl",
            b"CREATE \xef\xbf\xbd x \x81",
            Err("malformed database schema (tbl) - near \"\u{fffd}\": syntax error"),
        ),
        (
            SUBSTRINGS,
            b"no such table",
            b"CREATE GARBAGE x",
            Err("malformed database schema (no such table) - near \"GARBAGE\": syntax error"),
        ),
        // `SQLite` compares the names, and looks for them in the other tables.
        (
            "state_meta",
            b"state_meta",
            b"CREATE TABLE state_meta(x\x81,x\x81)",
            Ok("byte 0x81 in position 65: invalid start byte"),
        ),
        (
            "state_meta",
            b"state_meta",
            b"CREATE TABLE state_meta(x\xef\xbf\xbd,x\xef\xbf\xbd,y\x81)",
            Err("malformed database schema (state_meta) - duplicate column name: x\u{fffd}"),
        ),
        (
            "idx_sessions_source",
            b"idx_sessions_source",
            b"CREATE INDEX idx_sessions_source ON sessions(source\x81)",
            Ok("byte 0x81 in position 72: invalid start byte"),
        ),
        (
            "idx_sessions_source",
            b"idx_sessions_source",
            b"CREATE INDEX idx_sessions_source ON sessions\x81(source)",
            Ok("byte 0x81 in position 78: invalid start byte"),
        ),
        (
            WORDS,
            b"messages_fts",
            b"CREATE VIRTUAL TABLE messages_fts USING a\x81(content)",
            Ok("byte 0x81 in position 17: invalid start byte"),
        ),
        // The sign U+100000 is no broken part.
        (
            WORDS,
            b"messages_fts",
            b"CREATE VIRTUAL TABLE messages_fts USING a\xf4\x80\x80\x80\x81(content)",
            Ok("byte 0x81 in position 21: invalid start byte"),
        ),
        (
            WORDS,
            b"messages_fts",
            b"CREATE VIRTUAL TABLE messages_fts USING a\xf4\x80\x80\x80\xef\xbf\xbd(content) -- \x81",
            Err("no such module: a\u{100000}\u{fffd}"),
        ),
    ];

    /// Puts another name and text into the list of tables.
    fn change_entry(path: &Path, old: &str, name: &[u8], sql: &[u8]) {
        let conn = Connection::open(path).unwrap();
        conn.pragma_update(None, "writable_schema", true).unwrap();
        let changed = conn.execute(
            "UPDATE sqlite_master SET name = CAST(?1 AS TEXT), sql = CAST(?2 AS TEXT),
                 type = CASE WHEN CAST(?2 AS TEXT) LIKE 'CREATE VIEW%' THEN 'view' ELSE type END,
                 tbl_name = CASE tbl_name WHEN name THEN CAST(?1 AS TEXT) ELSE tbl_name END
             WHERE name = ?3",
            (name, sql, old),
        );
        assert_eq!(changed.unwrap(), 1);
        // The next connection must read the list again.
        let version: i64 = conn
            .pragma_query_value(None, "schema_version", |row| row.get(0))
            .unwrap();
        conn.pragma_update(None, "schema_version", version + 1)
            .unwrap();
    }

    /// DAM-006: `_fts_table_probe` in `persistence/sqlite/_schema.py` of Hermes. Python cannot decode a text about damage
    /// with other bytes than UTF-8, and then the file opens with a warning. A name can also have the sign U+FFFD itself.
    /// Hermes gave these answers. The first one is for the file of `TestSchemaBytesDecodeError`.
    #[test]
    fn only_a_text_with_broken_bytes_opens_a_damaged_list_of_tables() {
        if !is_alone(
            "search_index::tests::only_a_text_with_broken_bytes_opens_a_damaged_list_of_tables",
        ) {
            return;
        }
        let log = Log::start();
        let mut expected = Vec::new();
        // A private sign for each broken part would need more signs than there are.
        let signs: String = ('\u{100000}'..='\u{10fffd}').collect();
        let start = b"CREATE VIRTUAL TABLE messages_fts /*";
        let sql = [start, signs.as_bytes(), b"*/ USING a\x81(content)"].concat();
        let answer = Ok("byte 0x81 in position 17: invalid start byte");
        let all_signs: DamagedList<'_> = (WORDS, b"messages_fts", &sql, answer);
        for (old, name, sql, answer) in DAMAGED_LISTS.iter().chain([&all_signs]) {
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join("state.db");
            drop(Store::open_alone(&path, StoreOptions::default()).unwrap());
            change_entry(&path, old, name, sql);
            let opened = Reader::open(&path, &StoreOptions::default(), ReadOptions::default());
            let found = opened.err().map(|error| error.to_string());
            assert_eq!(found.as_deref(), answer.err(), "{}", sql.escape_ascii());
            expected.extend(answer.ok().map(|problem| {
                format!(
                    "WARNING hermes_state: messages_fts probe encountered invalid UTF-8 in FTS content; search may return \
                     incomplete results until FTS is rebuilt: 'utf-8' codec can't decode {problem}",
                )
            }));
        }
        let mut lines = log.lines();
        lines.retain(|line| line.starts_with("WARNING"));
        assert_eq!(lines, expected);
    }

    /// The indexes with another text, that text, and what Hermes says: the lines of the log, or the error.
    type OtherIndex = (
        &'static [&'static str],
        &'static [u8],
        Result<&'static [&'static str], &'static str>,
    );

    /// Hermes gave these answers for a file that somebody only reads. The names of some modules fit more than one question.
    const OTHER_INDEXES: &[OtherIndex] = &[
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING fts5_alt(content)",
            Ok(&[
                "WARNING hermes_state: SQLite FTS5 unavailable for PATH; full-text session search disabled. Run `hermes \
                 update` to rebuild the venv with a current Python (managed uv guarantees FTS5). (underlying error: no such \
                 module: fts5_alt)",
            ]),
        ),
        (
            &[WORDS, SUBSTRINGS],
            b"CREATE VIRTUAL TABLE NAME USING FTS5_ALT(content)",
            Ok(&[
                "WARNING hermes_state: SQLite FTS5 unavailable for PATH; full-text session search disabled. Run `hermes \
                 update` to rebuild the venv with a current Python (managed uv guarantees FTS5). (underlying error: no such \
                 module: FTS5_ALT)",
            ]),
        ),
        (
            &[SUBSTRINGS],
            b"CREATE VIRTUAL TABLE NAME USING \"no such table fts5\"(content)",
            Ok(&[
                "WARNING hermes_state: SQLite FTS5 unavailable for PATH; full-text session search disabled. Run `hermes \
                 update` to rebuild the venv with a current Python (managed uv guarantees FTS5). (underlying error: no such \
                 module: no such table fts5)",
            ]),
        ),
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING \"NO SUCH TOKENIZER: TRIGRAM2 fts5\"(content)",
            Ok(&[
                "INFO hermes_state: SQLite trigram tokenizer unavailable for PATH (requires SQLite >= 3.34, this build is \
                 VERSION); CJK/substring search will fall back to LIKE: no such module: NO SUCH TOKENIZER: TRIGRAM2 fts5",
            ]),
        ),
        // `SQLite` looks for a tokenizer only when it needs one.
        (
            &[SUBSTRINGS],
            b"CREATE VIRTUAL TABLE NAME USING fts5(content, tokenize='trigram2')",
            Ok(&[]),
        ),
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING \"decode to utf-8 no such table\"(content)",
            Ok(&[]),
        ),
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING \"could not decode to utf-8 \"(content)",
            Ok(&[
                "WARNING hermes_state: messages_fts probe encountered invalid UTF-8 in FTS content; search may return \
                 incomplete results until FTS is rebuilt: no such module: could not decode to utf-8 ",
            ]),
        ),
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING fts5_alt\x81(content)",
            Ok(&[
                "WARNING hermes_state: messages_fts probe encountered invalid UTF-8 in FTS content; search may return \
                 incomplete results until FTS is rebuilt: 'utf-8' codec can't decode byte 0x81 in position 24: invalid start \
                 byte",
            ]),
        ),
        (
            &[WORDS],
            b"CREATE VIEW NAME AS SELECT * FROM gone\x81",
            Ok(&[
                "WARNING hermes_state: messages_fts probe encountered invalid UTF-8 in FTS content; search may return \
                 incomplete results until FTS is rebuilt: 'utf-8' codec can't decode byte 0x81 in position 24: invalid start \
                 byte",
            ]),
        ),
        (
            &[WORDS],
            b"CREATE VIRTUAL TABLE NAME USING other(content)",
            Err("no such module: other"),
        ),
        (
            &[SUBSTRINGS],
            b"CREATE VIRTUAL TABLE NAME USING other(content)",
            Err("no such module: other"),
        ),
    ];

    /// `_fts_table_probe` in `persistence/sqlite/_schema.py` of Hermes (ferrmes-2yf, ferrmes-3fk).
    #[test]
    fn an_index_that_this_sqlite_does_not_have_stops_no_reader() {
        if !is_alone("search_index::tests::an_index_that_this_sqlite_does_not_have_stops_no_reader")
        {
            return;
        }
        let log = Log::start();
        let mut expected = Vec::new();
        for (tables, sql, answer) in OTHER_INDEXES {
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join("state.db");
            drop(Store::open_alone(&path, StoreOptions::default()).unwrap());
            let name = b"NAME";
            let place = sql.windows(name.len()).position(|part| part == name);
            let (start, end) = sql.split_at(place.unwrap());
            for table in *tables {
                let sql = [start, table.as_bytes(), &end[name.len()..]].concat();
                change_entry(&path, table, table.as_bytes(), &sql);
            }
            let opened = Reader::open(&path, &StoreOptions::default(), ReadOptions::default());
            let found = opened.err().map(|error| error.to_string());
            assert_eq!(found.as_deref(), answer.err(), "{}", sql.escape_ascii());
            expected.extend(answer.unwrap_or_default().iter().map(|line| {
                line.replace("PATH", &path.display().to_string())
                    .replace("VERSION", rusqlite::version())
            }));
        }
        let mut lines = log.lines();
        lines.retain(|line| line.contains("SQLite") || line.contains("probe"));
        assert_eq!(lines, expected);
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
