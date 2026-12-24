//! The open file, and the transactions on it.

use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

use crate::{StoreError, lock_holders::log_write_lock_holders, private_file::make_private, schema};

/// How long opens, reads and writes wait for another program that writes to the file, as in Hermes.
const WAIT_TO_OPEN: Duration = Duration::from_secs(20);
const WAIT_TO_READ: Duration = Duration::from_secs(5);
const WAIT_TO_WRITE: Duration = Duration::from_mins(1);

/// An open `state.db`.
///
/// Each call waits for the file, so an async program must call it on a thread for blocking work.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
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
        let store = Self::open_quietly(path, profile);
        if let Err(StoreError::Locked) = store {
            log_write_lock_holders(path, WAIT_TO_OPEN);
        }
        store
    }

    /// Leaves the log to the caller, and so does [`write_quietly`](Self::write_quietly).
    fn open_quietly(path: &Path, profile: Option<&str>) -> Result<Self, StoreError> {
        make_private(path)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)?;
        conn.busy_timeout(WAIT_TO_OPEN)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        configure_wal_companions(&conn)?;
        let mut store = Self {
            conn,
            profile: profile.map(str::to_owned),
        };
        if !schema::exists(&store.conn)? {
            use_write_ahead_log(&store.conn)?;
            store.write_quietly(|tx| {
                // Another program can have made the tables a moment ago.
                if schema::exists(tx)? {
                    return Ok(());
                }
                schema::create(tx)
            })?;
        }
        schema::check_version(&store.conn)?;
        Ok(store)
    }

    pub(crate) fn reader(&self) -> Result<&Connection, StoreError> {
        self.conn.busy_timeout(WAIT_TO_READ)?;
        Ok(&self.conn)
    }

    /// Does work that changes the file. All of its changes stay, or none of them.
    pub(crate) fn write<T>(
        &mut self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.write_with_timeout(WAIT_TO_WRITE, work)
    }

    fn write_with_timeout<T>(
        &mut self,
        wait: Duration,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.conn.busy_timeout(wait)?;
        let result = self.write_quietly(work);
        if let Err(StoreError::Locked) = result {
            let path = self.conn.path().unwrap_or_default();
            log_write_lock_holders(Path::new(path), wait);
        }
        result
    }

    fn write_quietly<T>(
        &mut self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = work(&tx)?;
        tx.commit()?;
        Ok(result)
    }
}

fn configure_wal_companions(conn: &Connection) -> rusqlite::Result<()> {
    // Return unused journal space after large transactions, as Hermes does.
    conn.pragma_update(None, "journal_size_limit", 64 * 1024 * 1024)?;
    // macOS needs a full sync at checkpoints to keep them durable through shutdown.
    #[cfg(target_os = "macos")]
    conn.pragma_update(None, "checkpoint_fullfsync", true)?;
    Ok(())
}

/// Lets others read while somebody writes. This is only for a new file: Hermes can have chosen another way to write an
/// existing one, for example on a network disk.
fn use_write_ahead_log(conn: &Connection) -> Result<(), StoreError> {
    // SQLite does not wait here if another program changes the same new file, because each could wait for the other.
    let deadline = Instant::now() + WAIT_TO_OPEN;
    loop {
        match conn
            .pragma_update(None, "journal_mode", "wal")
            .map_err(StoreError::from)
        {
            Err(StoreError::Locked) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, SessionId, Source};

    use super::*;

    #[test]
    fn new_and_reopened_connections_have_the_hermes_wal_settings() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        for _ in 0..2 {
            let store = Store::open(&path, None).unwrap();
            let pragma = |name| {
                store
                    .conn
                    .pragma_query_value(None, name, |row| row.get::<_, i64>(0))
                    .unwrap()
            };
            assert_eq!(pragma("journal_size_limit"), 67_108_864);
            assert_eq!(
                pragma("checkpoint_fullfsync"),
                i64::from(cfg!(target_os = "macos"))
            );
            assert_eq!(pragma("synchronous"), 2);
        }
    }

    #[test]
    fn reads_time_out_under_an_exclusive_lock_and_recover() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        drop(Store::open(&path, None).unwrap());
        let other = Connection::open(&path).unwrap();
        other.execute_batch("PRAGMA journal_mode=DELETE").unwrap();
        let mut store = Store::open(&path, None).unwrap();
        let id = SessionId::new("s").unwrap();
        let session = NewSession::new(id.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert!(matches!(store.session(&id), Err(StoreError::Locked)));
        other.execute_batch("COMMIT").unwrap();
        assert!(store.session(&id).unwrap().is_some());

        let timeout = |store: &Store| {
            store
                .conn
                .pragma_query_value(None, "busy_timeout", |row| row.get::<_, u32>(0))
                .unwrap()
        };
        assert_eq!(timeout(&store), 5_000);
        store.create_session(&session).unwrap();
        assert_eq!(timeout(&store), 60_000);
        assert!(store.messages(&id).unwrap().is_empty());
        assert_eq!(timeout(&store), 5_000);
    }

    #[test]
    fn a_write_that_cannot_get_the_file_says_so() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, None).unwrap();
        let session = NewSession::new(SessionId::new("s").unwrap(), Source::new("cli").unwrap());
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(matches!(
            store.write_with_timeout(Duration::ZERO, |_| Ok(())),
            Err(StoreError::Locked)
        ));
        other.execute_batch("COMMIT").unwrap();
        store.create_session(&session).unwrap();
    }
}
