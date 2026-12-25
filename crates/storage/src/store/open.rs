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
        let mut store = match open_or_replace(wait, path, &options) {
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
        let number = store.name_file();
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
    let lock = lock_first_open(path).map_err(|source| StoreError::File {
        path: path.to_owned(),
        source,
    })?;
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
    let new_path = set_aside(path, held).map_err(|source| StoreError::File {
        path: path.to_owned(),
        source,
    })?;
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
        journal::choose(&conn, LABEL, &options.database)?;
        // Another program can hold the file. The choice is only the usual mode then, and not the one of the file.
        let uses_log = journal::present_mode(&conn)? == Some(JournalMode::WriteAheadLog);
        restrict_all(path)?;
        apply_settings(&conn, LABEL, &options.database)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let place = Place {
            database: path,
            hermes_home: options.home.as_deref(),
        };
        let index = if schema::exists(&conn)? {
            schema::check_version(&conn)?;
            complete(&conn, place)?
        } else {
            // One transaction is faster than one for each table, and nobody sees half of a file.
            let tx = Transaction::new_unchecked(&conn, TransactionBehavior::Immediate)?;
            let index = complete(&tx, place)?;
            tx.commit()?;
            index
        };
        Ok(Self {
            conn,
            index,
            uses_log,
        })
    }

    /// Returns the number of the file. Without a number, the store still sees most files that somebody put in its place.
    fn name_file(&mut self) -> Option<u32> {
        let number = schema::name_file(&self.conn);
        if number.is_ok() {
            // Puts the number into the file. The next checkpoint does it too.
            copy_log(&self.conn).ok();
        }
        number
            .inspect_err(|error| {
                let error = sqlite_message(error);
                debug!(target: LOG, "state.db generation stamp skipped: {error}");
            })
            .ok()
    }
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
