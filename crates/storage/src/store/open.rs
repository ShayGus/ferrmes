//! The steps from a path to an open file.

use std::{path::Path, time::Duration};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::{debug, error};

use crate::{
    Store, StoreError, StoreOptions,
    error::{LOG_LOST, is_schema_damage, sqlite_message},
    files::{
        folder, folder_of,
        header::NoDatabase,
        live::LiveConnection,
        lock_file::FileLock,
        private::{make_private, restrict_all},
        set_aside::{lock_first_open, set_aside},
        writable,
    },
    hermes_format::LOG,
    holders::{log_write_lock_holders, uses_deleted_log},
    journal::{self, JournalMode, apply_settings},
    repair, schema,
    search_index::{Place, SearchIndex},
};

use super::{guard::Guard, patience::Patience, write::BUSY_TIMEOUT};

/// How long an open waits for another program that writes to the file, as in Hermes.
pub(super) const WAIT_TO_OPEN: Duration = Duration::from_secs(20);
/// The name of the file in the log lines.
const LABEL: &str = "state.db";

impl Store {
    /// Opens the database of a home, or makes it. If the file is empty or no database, it moves aside, and a new one
    /// takes its place.
    ///
    /// # Errors
    ///
    /// If the file cannot be used, or if it has the form of an older Hermes.
    pub fn open(path: &Path, options: StoreOptions) -> Result<Self, StoreError> {
        Self::open_for(WAIT_TO_OPEN, path, options)
    }

    pub(super) fn open_for(
        wait: Duration,
        path: &Path,
        options: StoreOptions,
    ) -> Result<Self, StoreError> {
        let home = options.home.as_deref();
        folder::make(folder_of(path), home)?;
        let store = match open_or_replace(wait, path, &options) {
            Err(StoreError::Sqlite(error))
                if is_schema_damage(&error) && repair::is_first_try(path) =>
            {
                error!(
                    target: LOG,
                    "state.db schema is malformed ({}) — attempting automatic repair (a backup copy is made first).",
                    sqlite_message(&error),
                );
                if !repair::repair(path, &options) {
                    return Err(error.into());
                }
                Opened::patiently(wait, path, &options)?
            }
            opened => opened?,
        };
        let number = store.name_file()?;
        Ok(Self {
            guard: Guard::new(path, number, store.uses_log),
            conn: store.conn,
            index: store.index,
            writes: 0,
            profile: options.profile,
            hermes_home: options.home,
            is_closed: false,
        })
    }
}

fn open_or_replace(
    wait: Duration,
    path: &Path,
    options: &StoreOptions,
) -> Result<Opened, StoreError> {
    let home = options.home.as_deref();
    if path.exists() && NoDatabase::at(path).is_none() {
        writable::check(path, LABEL, home)?;
        move_invalid(path, None)?;
        return Opened::patiently(wait, path, options);
    }
    // Two programs that start now would both make the file. The folder must allow the file for the lock.
    writable::check_folder(path, LABEL, home)?;
    let lock = lock_first_open(path)?;
    // Only now: before the lock, another program could move the file away in the middle of the check.
    writable::check(path, LABEL, home)?;
    move_invalid(path, lock.as_ref())?;
    Opened::patiently(wait, path, options)
}

/// Moves a file that is no database aside. An error means that the file is still there.
fn move_invalid(path: &Path, held: Option<&FileLock>) -> Result<(), StoreError> {
    if NoDatabase::at(path).is_none() {
        return Ok(());
    }
    let size = path
        .metadata()
        .map_or_else(|_| "-1".to_owned(), |metadata| metadata.len().to_string());
    let new_path = set_aside(path, held)?;
    let place = new_path.as_ref().map_or_else(
        || "left in place (it could not be moved aside)".to_owned(),
        |new_path| format!("moved aside to {}", new_path.display()),
    );
    let message = format!(
        "state.db was empty or damaged ({size} bytes) and has been {place}; Hermes started with a fresh, empty session \
         database. To bring old sessions back, run `hermes sessions recover --source {} --inspect-only`, or restore a \
         snapshot with `/snapshot list` then `/snapshot restore <id>` (terminal `hermes` chat only).",
        new_path.as_deref().unwrap_or(path).display(),
    );
    error!(target: LOG, "{message}");
    if new_path.is_none() && NoDatabase::at(path).is_some() {
        return Err(StoreError::NoDatabase(message));
    }
    Ok(())
}

/// A connection to a file with all tables.
struct Opened {
    conn: LiveConnection,
    index: SearchIndex,
    uses_log: bool,
}

impl Opened {
    /// Waits for other programs. One of them can hold the file for seconds, for example while it makes the file smaller.
    fn patiently(wait: Duration, path: &Path, options: &StoreOptions) -> Result<Self, StoreError> {
        let patience = Patience::new(wait);
        loop {
            match Self::try_once(path, options) {
                // With `JournalUnknown`, another program holds the file too.
                Err(error @ (StoreError::Locked | StoreError::JournalUnknown)) => {
                    if !patience.long_pause() {
                        log_write_lock_holders(path, patience.total());
                        return Err(error);
                    }
                }
                result => return result,
            }
        }
    }

    fn try_once(path: &Path, options: &StoreOptions) -> Result<Self, StoreError> {
        if uses_deleted_log(path) {
            error!(target: LOG, "{LOG_LOST}");
            return Err(StoreError::LogLost);
        }
        make_private(path)?;
        let conn = LiveConnection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        let chosen = journal::choose(&conn, LABEL, &options.database)?;
        // Another program can hold the file. The choice is only the usual mode then, and not the one of the file.
        let uses_log = confirmed_wal(&chosen, &conn)?;
        restrict_all(path)?;
        apply_settings(&conn, LABEL, &options.database)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let place = Place {
            database: path,
            hermes_home: options.home.as_deref(),
        };
        let index = if !schema::exists(&conn)?
            && let Some(tx) = creation_transaction(&conn)?
        {
            let index = complete(&tx, place)?;
            tx.commit()?;
            index
        } else {
            schema::check_version(&conn)?;
            complete(&conn, place)?
        };
        Ok(Self {
            conn,
            index,
            uses_log,
        })
    }

    /// Returns the number of the file. Without a number, the store still sees most files that somebody put in its place.
    fn name_file(&self) -> Result<Option<u32>, StoreError> {
        match schema::name_file(&self.conn) {
            Ok(number) => {
                copy_log(&self.conn).ok();
                Ok(Some(number))
            }
            Err(error @ (StoreError::Sqlite(_) | StoreError::Locked)) => {
                debug!(target: LOG, "state.db generation stamp skipped: {error}");
                Ok(schema::application_id(&self.conn)
                    .ok()
                    .filter(|id| *id != 0))
            }
            Err(error) => Err(error),
        }
    }
}

fn confirmed_wal(chosen: &JournalMode, conn: &Connection) -> rusqlite::Result<bool> {
    Ok(*chosen == JournalMode::WriteAheadLog
        && journal::present_mode(conn)? == Some(JournalMode::WriteAheadLog))
}

fn creation_transaction(conn: &Connection) -> rusqlite::Result<Option<Transaction<'_>>> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    if schema::exists(&tx)? {
        tx.rollback()?;
        return Ok(None);
    }
    Ok(Some(tx))
}

fn complete(conn: &Connection, place: Place<'_>) -> Result<SearchIndex, StoreError> {
    schema::complete(conn, folder_of(place.database))?;
    schema::mark_new(conn)?;
    schema::make_titles_unique(conn)?;
    let index = SearchIndex::prepare(conn, place)?;
    index.mark_version(conn)?;
    Ok(index)
}

/// Copies what it can from the log into the file, without a wait for others.
pub(super) fn copy_log(conn: &Connection) -> rusqlite::Result<(i64, i64)> {
    conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
        Ok((row.get(1)?, row.get(2)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_yields_to_a_schema_committed_after_the_first_look()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let writer = Connection::open(&path)?;
        writer.execute_batch("PRAGMA journal_mode=WAL; BEGIN IMMEDIATE; CREATE TABLE schema_version(version INTEGER)")?;
        let reader = Connection::open(&path)?;
        assert!(!schema::exists(&reader)?);
        writer.execute_batch("COMMIT")?;
        assert!(creation_transaction(&reader)?.is_none());
        assert!(reader.is_autocommit());
        Ok(())
    }

    #[test]
    fn stale_indexes_rebuild_even_without_the_version_table()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let open = || Store::open(&path, StoreOptions::default());
        let store = open()?;
        SearchIndex::leave_out(&store.conn)?;
        store.conn.execute_batch(
            "DROP TABLE schema_version;
             INSERT INTO sessions(id, source, started_at) VALUES ('s', 'cli', 1);
             INSERT INTO messages(session_id, role, content, timestamp) VALUES ('s', 'user', 'needle', 2)",
        )?;
        store.close().unwrap();

        let store = open()?;
        assert!(!schema::meta::has(&store.conn, "fts_stale")?);
        for table in ["messages_fts", "messages_fts_trigram"] {
            let sql = format!("SELECT content FROM {table} WHERE {table} MATCH 'needle'");
            assert_eq!(
                store
                    .conn
                    .query_one(&sql, [], |row| row.get::<_, String>(0))?,
                "needle"
            );
        }
        Ok(())
    }

    #[test]
    fn wal_requires_both_selection_and_confirmation() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let conn = Connection::open(&path)?;
        let wal = JournalMode::WriteAheadLog;
        let delete = JournalMode::Other("delete".into());
        conn.execute_batch("PRAGMA journal_mode=DELETE")?;
        assert!(!confirmed_wal(&wal, &conn)?);
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        assert!(!confirmed_wal(&delete, &conn)?);
        assert!(confirmed_wal(&wal, &conn)?);
        Ok(())
    }

    #[test]
    fn stamping_uses_the_available_prefix_and_rejects_invalid_hex()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let open = || Store::open(&path, StoreOptions::default());
        let store = open()?;
        let set = |name| -> rusqlite::Result<()> {
            store.conn.pragma_update(None, "application_id", 0)?;
            schema::meta::set(&store.conn, "db_file_generation", name)
        };
        set("abcdef")?;
        let second = open()?;
        assert_eq!(schema::application_id(&second.conn)?, 11_259_375);
        drop(second);
        set("invalid")?;
        assert_eq!(
            open().unwrap_err().to_string(),
            "invalid literal for int() with base 16: 'invalid'"
        );
        Ok(())
    }

    #[test]
    fn generation_blobs_follow_python_truth_and_bytes_repr()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let open = || Store::open(&path, StoreOptions::default());
        let store = open()?;
        let set = |bytes: &[u8]| -> rusqlite::Result<()> {
            store.conn.pragma_update(None, "application_id", 0)?;
            store.conn.execute(
                "UPDATE state_meta SET value = ? WHERE key = 'db_file_generation'",
                [bytes],
            )?;
            Ok(())
        };
        set(b"")?;
        assert_ne!(schema::application_id(&open()?.conn)?, 0);
        set(b"abc")?;
        assert!(matches!(open(), Err(StoreError::InvalidGeneration(prefix)) if prefix == "b'abc'"));
        assert_eq!(schema::application_id(&store.conn)?, 0);
        Ok(())
    }

    #[test]
    fn a_failed_stamp_still_finds_the_number_in_the_log() -> Result<(), Box<dyn std::error::Error>>
    {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let opened = Opened::try_once(&path, &StoreOptions::default())?;
        opened
            .conn
            .execute_batch("DROP TABLE state_meta; PRAGMA application_id=42")?;
        assert_eq!(crate::files::header::file_number(&path), None);
        assert_eq!(opened.name_file()?, Some(42));
        Ok(())
    }
}
