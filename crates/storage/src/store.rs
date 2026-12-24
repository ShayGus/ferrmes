//! The file, its tables and the work with it.

use std::{
    fs::{self, OpenOptions, Permissions},
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, Row, Transaction, TransactionBehavior, types::FromSql};
use rustix::process::geteuid;
use tracing::warn;
use uuid::Uuid;

use crate::StoreError;

/// Made by Hermes: see `test-kit/store_oracle.py`.
const SCHEMA: &str = include_str!("schema.sql");
/// The version of the tables that Hermes v1.0.8 makes.
const SCHEMA_VERSION: i64 = 35;

/// How long an open and a write wait for another program that writes to the file, as in Hermes.
const WAIT_TO_OPEN: Duration = Duration::from_secs(20);
const WAIT_TO_WRITE: Duration = Duration::from_mins(1);

/// Only the owner can read and change the file.
const PRIVATE: u32 = 0o600;

/// An open `state.db`.
///
/// Each call waits for the file, so an async program must call it on a thread for blocking work.
#[derive(Debug)]
pub struct Store {
    pub(crate) base: Connection,
    /// The profile that this home belongs to, if it is one.
    pub(crate) profile: Option<String>,
}

impl Store {
    /// Opens the database of a home, or makes it. The folder must exist.
    ///
    /// `profile` is the name of the profile that the home belongs to. A new chat gets it.
    ///
    /// # Errors
    ///
    /// If the file cannot be used, or if it has the form of an older Hermes.
    pub fn open(path: &Path, profile: Option<&str>) -> Result<Self, StoreError> {
        keep_private(path).map_err(|(path, source)| StoreError::File { path, source })?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let base = Connection::open_with_flags(path, flags)?;
        base.busy_timeout(WAIT_TO_OPEN)?;
        base.pragma_update(None, "foreign_keys", true)?;
        let mut store = Self {
            base,
            profile: profile.map(str::to_owned),
        };
        if !has_tables(&store.base)? {
            use_write_ahead_log(&store.base)?;
            store.write(|change| {
                // Another program can have made the tables a moment ago.
                if !has_tables(change)? {
                    make_tables(change)?;
                }
                Ok(())
            })?;
        }
        let version =
            store
                .base
                .query_one("SELECT MAX(version) FROM schema_version", [], |row| {
                    row.get(0)
                })?;
        if version < SCHEMA_VERSION {
            return Err(StoreError::TooOld(version));
        }
        store.base.busy_timeout(WAIT_TO_WRITE)?;
        Ok(store)
    }

    /// Does work that changes the file. All of its changes stay, or none of them.
    pub(crate) fn write<T>(
        &mut self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let change = self
            .base
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = work(&change)?;
        change.commit()?;
        Ok(done)
    }
}

/// The value of a cell. A damaged one counts as empty, because it must not hide the rest of a chat: Python takes a
/// value of each type from a cell, but Rust does not.
pub(crate) fn cell<T: FromSql + Default>(row: &Row<'_>, column: &str) -> rusqlite::Result<T> {
    use rusqlite::Error::{FromSqlConversionFailure, InvalidColumnType, Utf8Error};
    match row.get(column) {
        Err(error @ (InvalidColumnType(..) | FromSqlConversionFailure(..) | Utf8Error(..))) => {
            warn!(%error, column, "a stored value is damaged, so it is not used");
            Ok(T::default())
        }
        value => value,
    }
}

/// Makes the file if it is missing, and takes the rights of other users away from it and from the two files that
/// `SQLite` puts beside it. The chats in them are private.
fn keep_private(path: &Path) -> Result<(), (PathBuf, io::Error)> {
    // An existing file is not opened here: a close would drop the locks that this program has on it.
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE)
        .open(path);
    if let Err(error) = made
        && error.kind() != ErrorKind::AlreadyExists
    {
        return Err((path.to_owned(), error));
    }
    for end in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_owned();
        file.push(end);
        let file = PathBuf::from(file);
        let about = match fs::symlink_metadata(&file) {
            Ok(about) => about,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err((file, error)),
        };
        if about.is_symlink() {
            // The owner can keep the database on another disk. A link of somebody else is a trap.
            let me = geteuid().as_raw();
            let is_mine = end.is_empty()
                && about.uid() == me
                && fs::metadata(&file).is_ok_and(|target| target.uid() == me);
            if !is_mine {
                let error = io::Error::other("it is a link that this user did not make");
                return Err((file, error));
            }
        } else if about.is_file()
            && let Err(error) = fs::set_permissions(&file, Permissions::from_mode(PRIVATE))
        {
            return Err((file, error));
        }
    }
    Ok(())
}

/// Lets others read while somebody writes. This is only for a new file: Hermes can have chosen another way to write an
/// existing one, for example on a network disk.
fn use_write_ahead_log(base: &Connection) -> Result<(), StoreError> {
    // SQLite does not wait here if another program changes the same new file, because each could wait for the other.
    let end = Instant::now() + WAIT_TO_OPEN;
    loop {
        match base
            .pragma_update(None, "journal_mode", "wal")
            .map_err(StoreError::from)
        {
            Err(StoreError::Locked) if Instant::now() < end => {
                thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// `Connection::table_exists` does not see the tables that another program made a moment ago.
fn has_tables(base: &Connection) -> rusqlite::Result<bool> {
    base.prepare("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'schema_version'")?
        .exists([])
}

/// Fills a new file as Hermes does.
fn make_tables(change: &Transaction<'_>) -> Result<(), StoreError> {
    change.execute_batch(SCHEMA)?;
    change.execute("INSERT INTO schema_version VALUES (?)", [SCHEMA_VERSION])?;
    let generation = Uuid::new_v4();
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false);
    let mut note = change.prepare("INSERT INTO state_meta (key, value) VALUES (?, ?)")?;
    for (key, value) in [
        ("store_instance_id", Uuid::new_v4().to_string()),
        ("store_created_at_utc", now),
        // Hermes repairs older files one time. A new file needs no repair.
        ("message_uid_backfill", "1".to_owned()),
        ("legacy_refusal_repair", "1".to_owned()),
        ("fts_storage_version", "3".to_owned()),
        ("db_file_generation", generation.simple().to_string()),
    ] {
        note.execute((key, value))?;
    }
    // Hermes sees by this number that somebody put another file in this place. It must not be 0.
    let (start, ..) = generation.as_fields();
    change.pragma_update(None, "application_id", (start & 0x7FFF_FFFF).max(1))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{NewSession, SessionId, Source};

    use super::*;

    #[test]
    fn a_write_that_cannot_get_the_file_says_so() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, None).unwrap();
        store.base.busy_timeout(Duration::ZERO).unwrap();
        let chat = NewSession::new(SessionId::new("s").unwrap(), Source::new("cli").unwrap());
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(matches!(
            store.create_session(&chat),
            Err(StoreError::Locked)
        ));
        other.execute_batch("COMMIT").unwrap();
        store.create_session(&chat).unwrap();
    }
}
