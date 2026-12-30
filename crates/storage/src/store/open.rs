//! The steps from a path to an open file.

use std::{path::Path, time::Duration};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::{debug, error};

use crate::{
    StoreError, StoreOptions,
    error::{LOG_LOST_LOG, is_schema_damage, sqlite_message},
    files::{
        folder, folder_of,
        header::NoDatabase,
        live::LiveConnection,
        lock_file::FileLock,
        private::{make_private, restrict_all},
        set_aside::{lock_first_open, set_aside},
        writable,
    },
    hermes_format::{LOG, show_path},
    holders::{log_write_lock_holders, uses_deleted_log},
    journal::{self, JournalMode, apply_settings},
    refusals, repair, schema,
    search_index::{Place, SearchIndex},
};

use super::{last_open_error, patience::Patience, write::BUSY_TIMEOUT};

/// How long an open waits for another program that writes to the file, as in Hermes.
pub(super) const WAIT_TO_OPEN: Duration = Duration::from_secs(20);
/// How long an open repairs the rows of an older file. The next open goes on. In a test on a busy computer, a second can be
/// too short for a few rows.
pub(crate) const TIME_FOR_OLD_ROWS: Duration = if cfg!(test) {
    Duration::from_mins(5)
} else {
    Duration::from_secs(1)
};
/// The name of the file in the log lines.
pub(super) const LABEL: &str = "state.db";

/// Opens the file, or makes it. If the file is empty or no database, it moves aside, and a new one takes its place. An
/// older database gets the present tables.
pub(super) fn open_file(
    wait: Duration,
    path: &Path,
    options: &StoreOptions,
) -> Result<(Opened, Option<u32>), StoreError> {
    folder::make(folder_of(path), options.home.as_deref())?;
    let opened = match open_or_replace(wait, path, options) {
        Err(StoreError::Sqlite(error))
            if is_schema_damage(&error) && repair::is_first_try(path) =>
        {
            error!(
                target: LOG,
                "state.db schema is malformed ({}) — attempting automatic repair (a backup copy is made first).",
                sqlite_message(&error),
            );
            if !repair::repair(path, options) {
                return Err(error.into());
            }
            Opened::patiently(wait, path, options)?
        }
        opened => opened?,
    };
    let number = opened.name_file()?;
    Ok((opened, number))
}

/// A connection that writes, and whether the file has a write-ahead log.
pub(super) fn connect(
    path: &Path,
    options: &StoreOptions,
) -> Result<(LiveConnection, bool), StoreError> {
    let conn = LiveConnection::open_store(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let settings = options.database.now();
    let chosen = journal::choose(&conn, LABEL, &settings)?;
    // Another program can hold the file. The choice is only the usual mode then, and not the one of the file.
    let uses_log = confirmed_wal(&chosen, &conn)?;
    restrict_all(path)?;
    apply_settings(&conn, LABEL, &settings)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok((conn, uses_log))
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
        |new_path| format!("moved aside to {}", show_path(new_path)),
    );
    let target_shown = show_path(new_path.as_deref().unwrap_or(path));
    let log_message = format!(
        "state.db was empty or damaged ({size} bytes) and has been {place}; Hermes started with a fresh, empty session \
         database. To bring old sessions back, run `hermes sessions recover --source {target_shown} --inspect-only`, or restore a \
         snapshot with `/snapshot list` then `/snapshot restore <id>` (terminal `hermes` chat only).",
    );
    let message = format!(
        "state.db was empty or damaged ({size} bytes) and has been {place}; ferrmes started with a fresh, empty session \
         database. To bring old sessions back, run `ferrmes sessions recover --source {target_shown} --inspect-only`, or restore a \
         snapshot with `/snapshot list` then `/snapshot restore <id>` (terminal `hermes` chat only).",
    );
    error!(target: LOG, "{log_message}");
    last_open_error::set(message.clone());
    if new_path.is_none() && NoDatabase::at(path).is_some() {
        return Err(StoreError::NoDatabase {
            shown: message,
            log: log_message,
        });
    }
    Ok(())
}

/// A connection to a file with all tables.
pub(super) struct Opened {
    pub(super) conn: LiveConnection,
    pub(super) index: SearchIndex,
    pub(super) uses_log: bool,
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
            error!(target: LOG, "{LOG_LOST_LOG}");
            return Err(StoreError::LogLost);
        }
        make_private(path)?;
        let (conn, uses_log) = connect(path, options)?;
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
            complete(&conn, place)?
        };
        refusals::repair(&conn);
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
    schema::complete(conn, place.database)?;
    let mut index = SearchIndex::look(conn)?;
    schema::settle_version(conn, place, &mut index)?;
    schema::make_titles_unique(conn)?;
    index.prepare(conn, place)?;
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
    use crate::Store;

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
        let open = || Store::open_alone(&path, StoreOptions::default());
        let store = open()?;
        let set = |name| -> rusqlite::Result<()> {
            store.with_conn(|conn| conn.pragma_update(None, "application_id", 0))?;
            store.with_conn(|conn| schema::meta::set(conn, "db_file_generation", name))
        };
        set("abcdef")?;
        let second = open()?;
        assert_eq!(second.with_conn(schema::application_id)?, 11_259_375);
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
        let open = || Store::open_alone(&path, StoreOptions::default());
        let store = open()?;
        let set = |bytes: &[u8]| -> rusqlite::Result<()> {
            store.with_conn(|conn| conn.pragma_update(None, "application_id", 0))?;
            store.with_conn(|conn| {
                conn.execute(
                    "UPDATE state_meta SET value = ? WHERE key = 'db_file_generation'",
                    [bytes],
                )
            })?;
            Ok(())
        };
        set(b"")?;
        assert_ne!(open()?.with_conn(schema::application_id)?, 0);
        set(b"abc")?;
        assert!(matches!(open(), Err(StoreError::InvalidGeneration(prefix)) if prefix == "b'abc'"));
        assert_eq!(store.with_conn(schema::application_id)?, 0);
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
