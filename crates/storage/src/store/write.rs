//! The transactions that change the file.

use std::{path::Path, time::Duration};

use rusqlite::{Transaction, TransactionBehavior};
use tracing::{debug, error, warn};

use crate::{
    Store, StoreError,
    error::{is_file_damage, is_index_damage, is_lock, sqlite_message},
    files::log_header,
    hermes_format::LOG,
    holders::log_write_lock_holders,
    journal::is_disk_error,
    search_index::SearchIndex,
};

use super::{open::copy_log, patience::Patience};

/// How long a new chat and a new message wait for another program, as in Hermes.
pub(super) const WAIT_TO_WRITE: Duration = Duration::from_mins(1);
/// How long `SQLite` waits. The pauses of [`Patience`] do the rest.
pub(super) const BUSY_TIMEOUT: Duration = Duration::from_secs(1);
const WRITES_PER_CHECKPOINT: u64 = 50;
const WRITES_PER_MERGE: u64 = 1000;

/// Where a write stopped.
enum Failure {
    /// The work did not start, so nothing happened.
    Begin(rusqlite::Error),
    Work(StoreError),
}

impl From<Failure> for StoreError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Begin(error) => error.into(),
            Failure::Work(error) => error,
        }
    }
}

/// If a write that failed can start again from the beginning.
struct Retries {
    patience: Patience,
    /// The one new try after a disk error.
    had_disk_error: bool,
}

impl Retries {
    fn new(patience: Patience) -> Self {
        Self {
            patience,
            had_disk_error: false,
        }
    }

    /// Waits for a moment before it says yes.
    fn can_start_again(&mut self, failure: &Failure) -> bool {
        let error = match failure {
            Failure::Work(StoreError::Locked) => return self.patience.pause(),
            Failure::Begin(error) | Failure::Work(StoreError::Sqlite(error)) => error,
            Failure::Work(_) => return false,
        };
        if is_lock(error) || is_out_of_rows(error) {
            return self.patience.pause();
        }
        // After a disk error in the work, nobody knows if the change is in the file. So only a failed start counts.
        let can_retry = matches!(failure, Failure::Begin(_)) && is_disk_error(error);
        if can_retry && !self.had_disk_error {
            self.had_disk_error = true;
            return self.patience.pause();
        }
        false
    }
}

impl Store {
    /// Does work that changes the file. All of its changes stay, or none of them. The work can run more than one time.
    pub(crate) fn write<T>(
        &mut self,
        work: impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.write_for(WAIT_TO_WRITE, work)
    }

    pub(super) fn write_for<T>(
        &mut self,
        wait: Duration,
        mut work: impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.conn.busy_timeout(BUSY_TIMEOUT)?;
        let patience = Patience::new(wait);
        let mut retries = Retries::new(patience);
        loop {
            self.guard.check(&self.conn)?;
            let failure = match self.try_write(&mut work) {
                Ok(result) => {
                    self.after_write();
                    return Ok(result);
                }
                Err(failure) => failure,
            };
            if retries.can_start_again(&failure) {
                continue;
            }
            let error = match failure.into() {
                StoreError::Locked => {
                    log_write_lock_holders(self.path(), wait);
                    return Err(StoreError::WriteLocked { waited: wait });
                }
                StoreError::Sqlite(error) => error,
                other => return Err(other),
            };
            if is_file_damage(&error) || is_index_damage(&error) {
                // Another file in this place gives the same error.
                self.guard.check_file(&self.conn)?;
            }
            if self.take_index_out_of_use(&error, patience)? {
                continue;
            }
            if is_file_damage(&error) {
                let cause = sqlite_message(&error);
                return Err(self.guard.stop_for_damage(&self.conn, cause));
            }
            return Err(error.into());
        }
    }

    fn try_write<T>(
        &mut self,
        work: &mut impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, Failure> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Failure::Begin)?;
        let result = work(&tx).map_err(Failure::Work)?;
        tx.commit().map_err(|error| Failure::Work(error.into()))?;
        Ok(result)
    }

    /// The change is in the file already. So a problem in this work is only a line in the log.
    fn after_write(&mut self) {
        self.writes += 1;
        if self.writes.is_multiple_of(WRITES_PER_CHECKPOINT) {
            self.copy_log_into_file();
        }
        if self.writes.is_multiple_of(WRITES_PER_MERGE) {
            self.index.merge(&self.conn);
        }
    }

    /// Copies what it can without a wait for others. `SQLite` can also wait for all others and empty the log, but that
    /// damaged large files of Hermes.
    pub(super) fn copy_log_into_file(&mut self) {
        if self.guard.problem().is_some() {
            return;
        }
        self.guard.renew_locks();
        if let Some(damage) = log_header::damage(self.path()) {
            let path = self.path().display();
            warn!(target: LOG, "WAL checkpoint (PASSIVE) skipped for {path}: {damage}");
            return;
        }
        match copy_log(&self.conn) {
            Ok((in_log, copied)) if in_log > 0 => {
                debug!(target: LOG, "WAL checkpoint: {copied}/{in_log} pages checkpointed");
            }
            Ok(_) => {}
            Err(error) => {
                let error = sqlite_message(&error);
                warn!(target: LOG, "WAL checkpoint (PASSIVE) failed: {error}");
            }
        }
    }

    pub(super) fn copy_log_at_close(&self) {
        if let Err(error) = copy_log(&self.conn) {
            let error = sqlite_message(&error);
            debug!(target: LOG, "WAL checkpoint (PASSIVE) at close failed: {error}");
        }
    }

    /// Saves the messages without the search indexes, if the error is about one of these. Returns `true` if the write can
    /// try again.
    fn take_index_out_of_use(
        &mut self,
        reason: &rusqlite::Error,
        patience: Patience,
    ) -> Result<bool, StoreError> {
        if !self.index.is_in_use() || !is_index_damage(reason) {
            return Ok(false);
        }
        loop {
            // Another store can find damage in the file while this one waits.
            self.guard.check(&self.conn)?;
            let Err(error) = SearchIndex::leave_out(&self.conn) else {
                break;
            };
            let message = sqlite_message(&error);
            if is_lock(&error) && patience.pause() {
                continue;
            }
            error!(
                target: LOG,
                "Could not detach corrupt FTS indexes; canonical write still cannot proceed: {message}",
            );
            return Ok(false);
        }
        self.index.mark_out_of_use(reason);
        Ok(true)
    }

    pub(super) fn path(&self) -> &Path {
        self.guard.path()
    }
}

/// `SQLite` can give this error for a short time when many programs write.
fn is_out_of_rows(error: &rusqlite::Error) -> bool {
    sqlite_message(error)
        .to_lowercase()
        .contains("no more rows available")
}

#[cfg(test)]
mod tests {
    use std::thread;

    use rusqlite::{Connection, ffi};

    use crate::{StoreOptions, schema::meta, store::health::mark_damaged};

    use super::*;

    fn error(code: i32, text: &str) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(ffi::Error::new(code), Some(text.to_owned()))
    }

    /// The rules are those of `_execute_write` in Hermes.
    #[test]
    fn a_write_starts_again_only_when_nothing_can_happen_two_times() {
        type Build = fn() -> Failure;
        let cases: [(&str, Build, [bool; 3]); 7] = [
            (
                "another program holds the file at the start",
                || Failure::Begin(error(ffi::SQLITE_BUSY, "database is locked")),
                [true; 3],
            ),
            (
                "another program holds the file at the end",
                || Failure::Work(StoreError::Locked),
                [true; 3],
            ),
            (
                "SQLite has no more rows for a moment",
                || Failure::Work(error(ffi::SQLITE_ERROR, "No more rows available").into()),
                [true; 3],
            ),
            (
                "the disk fails at the start",
                || Failure::Begin(error(ffi::SQLITE_IOERR, "disk I/O error")),
                [true, false, false],
            ),
            (
                "the disk fails in the work",
                || Failure::Work(error(ffi::SQLITE_IOERR, "disk I/O error").into()),
                [false; 3],
            ),
            (
                "the file is damaged",
                || Failure::Begin(error(ffi::SQLITE_CORRUPT, "malformed")),
                [false; 3],
            ),
            (
                "the message has no role",
                || Failure::Work(StoreError::NoRole),
                [false; 3],
            ),
        ];
        for (name, failure, expected) in cases {
            let mut retries = Retries::new(Patience::new(Duration::from_mins(1)));
            assert_eq!(
                expected.map(|_| retries.can_start_again(&failure())),
                expected,
                "{name}"
            );
            let mut no_time = Retries::new(Patience::new(Duration::ZERO));
            assert!(!no_time.can_start_again(&failure()), "{name}");
        }
    }

    /// A store, and another connection that holds the file until it goes away.
    fn busy_store(path: &Path) -> (Store, Connection) {
        let store = Store::open(path, StoreOptions::default()).unwrap();
        store.conn.busy_timeout(Duration::ZERO).unwrap();
        let other = Connection::open(path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        (store, other)
    }

    fn is_index_out_of_use(store: &Store) -> bool {
        meta::has(&store.conn, "fts_stale").unwrap()
    }

    #[test]
    fn the_search_index_goes_out_of_use_after_a_wait() {
        let home = tempfile::tempdir().unwrap();
        let (mut store, other) = busy_store(&home.path().join("state.db"));
        let damage = error(ffi::SQLITE_CORRUPT_VTAB, "malformed");
        let no_time = Patience::new(Duration::ZERO);
        assert!(!store.take_index_out_of_use(&damage, no_time).unwrap());
        assert!(store.index.is_in_use() && !is_index_out_of_use(&store));
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(300));
                drop(other);
            });
            let patience = Patience::new(Duration::from_mins(1));
            assert!(store.take_index_out_of_use(&damage, patience).unwrap());
        });
        assert!(!store.index.is_in_use() && is_index_out_of_use(&store));
        // The same error cannot be about the index any more, so the write must not try again.
        assert!(!store.take_index_out_of_use(&damage, no_time).unwrap());
        assert!(matches!(
            store.write(|_| Err::<(), _>(error(ffi::SQLITE_CORRUPT_VTAB, "malformed").into())),
            Err(StoreError::Sqlite(_))
        ));
    }

    #[test]
    fn a_damaged_file_stops_the_wait_for_the_search_index() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let (mut store, _other) = busy_store(&path);
        let damage = error(ffi::SQLITE_CORRUPT_VTAB, "malformed");
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                mark_damaged(&path, "another store found it");
            });
            let patience = Patience::new(Duration::from_mins(1));
            assert!(matches!(
                store.take_index_out_of_use(&damage, patience),
                Err(StoreError::Damaged(_))
            ));
        });
        assert!(store.index.is_in_use() && !is_index_out_of_use(&store));
    }
}
