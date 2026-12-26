//! The open file.

#[cfg(test)]
mod file_cases;
mod guard;
mod health;
pub(crate) mod open;
mod patience;
mod read;
pub(crate) mod reader;
mod renewal;
mod test_run;
mod write;

use std::path::PathBuf;

use crate::{
    StoreError,
    files::live::LiveConnection,
    search_index::{Place, SearchIndex},
};

use guard::Guard;
pub use health::StorageProbe;

/// An open `state.db`.
///
/// Each call waits for the file, so an async program must call it on a thread for blocking work.
#[derive(Debug)]
pub struct Store {
    conn: LiveConnection,
    guard: Guard,
    index: SearchIndex,
    /// How many writes this store did.
    writes: u64,
    /// The profile that this home belongs to, if it is one.
    pub(crate) profile: Option<String>,
    hermes_home: Option<PathBuf>,
    is_closed: bool,
}

impl Store {
    /// Returns the saved chat labels, or `None` if the key has no entry.
    ///
    /// # Errors
    /// Returns a store error if the database cannot be read or the value is invalid.
    pub fn chat_labels(&self, key: &str) -> Result<Option<String>, StoreError> {
        use rusqlite::OptionalExtension as _;
        self.read(|db| {
            Ok(db
                .query_row("SELECT value FROM state_meta WHERE key=?", [key], |row| {
                    row.get(0)
                })
                .optional()?)
        })
    }

    /// Saves the latest chat labels for a Relay conversation.
    ///
    /// # Errors
    /// Returns a store error if the database write fails.
    pub fn record_chat_labels(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.write(|db| {
            db.execute(
                "INSERT OR REPLACE INTO state_meta(key,value) VALUES (?,?)",
                [key, value],
            )?;
            Ok(())
        })
    }

    /// Makes damaged search indexes again. Call it from time to time in a program that runs for days: the store takes a
    /// damaged index out of use, and an open repairs it only when no other program uses the file.
    ///
    /// Most calls do nothing, because the store waits between two tries. Returns `true` if the indexes work again.
    pub fn retry_search_index(&mut self) -> bool {
        let place = Place {
            database: self.guard.path(),
            hermes_home: self.hermes_home.as_deref(),
        };
        let is_safe = self.guard.problem().is_none();
        self.index.retry(&self.conn, place, is_safe)
    }

    /// Closes the file. A drop does the same, but it cannot return the error.
    ///
    /// # Errors
    ///
    /// If somebody deleted the write-ahead log while the store had it open, and the store cannot save it. The log has
    /// messages that are nowhere else, and it goes away with the store. So the store comes back, for another try.
    pub fn close(mut self) -> Result<(), (Box<Self>, StoreError)> {
        self.finish().map_err(|error| (Box::new(self), error))
    }

    fn finish(&mut self) -> Result<(), StoreError> {
        if self.is_closed {
            return Ok(());
        }
        if self.guard.settle(&self.conn)? {
            self.copy_log_at_close();
        }
        self.guard.release_locks();
        self.is_closed = true;
        Ok(())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // The log has the reason, and nobody is left who could try again.
        self.finish().ok();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use ferrmes_types::{NewSession, SessionId, Source, UserMessage};
    use rusqlite::Connection;

    use crate::{StoreOptions, testing::open_in_other_program};

    use super::*;

    fn pragma(store: &Store, name: &str) -> i64 {
        store
            .conn
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn new_and_reopened_connections_have_the_hermes_wal_settings() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || Store::open(&path, StoreOptions::default()).unwrap();
        // The first one stays open. A close deletes the log, and a program that another test starts at this moment has a
        // copy of the open files. So the next open would see a deleted log that is in use.
        for store in [open(), open()] {
            store.conn.busy_timeout(Duration::from_millis(321)).unwrap();
            store.read(|_| Ok(())).unwrap();
            assert_eq!(pragma(&store, "busy_timeout"), 321);
            assert_eq!(pragma(&store, "journal_size_limit"), 67_108_864);
            assert_eq!(
                pragma(&store, "checkpoint_fullfsync"),
                i64::from(cfg!(target_os = "macos"))
            );
            assert_eq!(pragma(&store, "synchronous"), 2);
        }
    }
    /// `test_delete_mode_read_waits_for_other_process_commit` in
    /// `tests/persistence_sqlite/core/test_delete_mode_read_busy_wait.py` of Hermes.
    fn a_read_waits_for_the_commit_of_another_program(is_reader: bool) {
        // Longer than the 1 s that a write waits, and much shorter than the 5 s of a read.
        const HOLD: Duration = Duration::from_secs(2);
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let options = StoreOptions {
            database: crate::DatabaseSettings::from_config(
                "database: {journal_mode: delete}",
                |text| text,
            ),
            ..StoreOptions::default()
        };
        let mut store = Store::open(&path, options).unwrap();
        let id = SessionId::new("s1").unwrap();
        let session = NewSession::new(id.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        store
            .append(&id, &UserMessage::new("hello").into())
            .unwrap();
        let mut holder = open_in_other_program(&path, "BEGIN EXCLUSIVE").unwrap();
        let held = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(HOLD);
                // It ends with its input, and lets the file go.
                assert!(holder.wait().unwrap().success());
            });
            let found = if is_reader {
                store.reader().unwrap().session(&id)
            } else {
                store.session(&id)
            };
            assert_eq!(found.unwrap().unwrap().message_count, Some(1));
            assert!(held.elapsed() >= HOLD);
        });
        // A write keeps its short wait, because it tries again.
        assert_eq!(pragma(&store, "busy_timeout"), 1_000);
    }

    #[test]
    fn a_reader_waits_for_the_commit_of_another_program() {
        a_read_waits_for_the_commit_of_another_program(true);
    }

    #[test]
    fn a_store_waits_with_a_read_for_the_commit_of_another_program() {
        a_read_waits_for_the_commit_of_another_program(false);
    }

    /// `_READ_BUSY_TIMEOUT_S` in Hermes.
    #[test]
    fn a_read_gives_up_after_5_seconds() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let options = StoreOptions {
            database: crate::DatabaseSettings::from_config(
                "database: {journal_mode: delete}",
                |text| text,
            ),
            ..StoreOptions::default()
        };
        let store = Store::open(&path, options).unwrap();
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let start = Instant::now();
        let read = store.session(&SessionId::new("s1").unwrap());
        assert!(matches!(read, Err(StoreError::Locked)));
        // SQLite counts only the time that it asked to sleep, and a busy computer sleeps longer.
        assert!((5..10).contains(&start.elapsed().as_secs()));
        other.execute_batch("COMMIT").unwrap();
        // A write keeps its short wait, also after a read that failed.
        assert_eq!(pragma(&store, "busy_timeout"), 1_000);
    }

    /// `test_append_message_survives_multi_second_lock_hold` in
    /// `tests/persistence_sqlite/core/test_write_lock_patience.py` of Hermes.
    #[test]
    fn a_new_message_waits_for_a_lock_of_some_seconds() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let id = SessionId::new("s1").unwrap();
        let session = NewSession::new(id.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let message = UserMessage::new("survived the lock");
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_secs(3));
                other.execute_batch("COMMIT").unwrap();
            });
            store.append(&id, &message.clone().into()).unwrap();
        });
        let messages = store.messages(&id).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].body, message.into());
    }

    /// `test_exhausted_patience_names_the_real_cause` in `tests/persistence_sqlite/core/test_write_lock_patience.py` of
    /// Hermes.
    #[test]
    fn a_write_that_waited_too_long_names_the_real_cause() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let error = store
            .write_for(Duration::from_millis(200), |_| Ok(()))
            .unwrap_err()
            .to_string();
        assert!(error.contains("another Hermes process"), "{error}");
        assert!(error.contains("healthy"), "{error}");
    }
    #[test]
    fn a_write_that_cannot_get_the_file_says_so() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let session = NewSession::new(SessionId::new("s").unwrap(), Source::new("cli").unwrap());
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(matches!(
            store.write_for(Duration::ZERO, |_| Ok(())),
            Err(StoreError::WriteLocked { .. })
        ));
        other.execute_batch("COMMIT").unwrap();
        store.create_session(&session).unwrap();
    }
}
