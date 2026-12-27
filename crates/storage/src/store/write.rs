//! The transactions that change the file.

use std::{sync::atomic::Ordering, time::Duration};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::{debug, error, warn};

use crate::{
    SqliteProblem, Store, StoreError,
    disk_space::{Reserve, process_paths},
    error::{
        is_disk_error, is_file_damage, is_index_damage, is_lock, is_out_of_rows, sqlite_message,
    },
    files::log_header,
    hermes_format::{LOG, show_path},
    holders::log_write_lock_holders,
    search_index::SearchIndex,
};

use super::{
    holder::{Holder, Writer},
    open::copy_log,
    patience::Patience,
    turn::Site,
};

/// How long a new chat and a new message wait for another program, as in Hermes.
pub(super) const WAIT_TO_WRITE: Duration = Duration::from_mins(1);
/// How long `SQLite` waits. The pauses of [`Patience`] do the rest.
pub(super) const BUSY_TIMEOUT: Duration = Duration::from_secs(1);
/// If a write takes longer, the next checkpoint does the work.
const WAIT_FOR_CHECKPOINT: Duration = Duration::from_secs(1);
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
        &self,
        work: impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.write_for(WAIT_TO_WRITE, work)
    }

    pub(crate) fn write_for<T>(
        &self,
        wait: Duration,
        work: impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let result = self
            .lease()
            .and_then(|lease| lease.holder.write(wait, work));
        if result
            .as_ref()
            .is_err_and(|error| error.sqlite_problem() == Some(SqliteProblem::DiskFull))
            && let Some((root, home)) = process_paths()
        {
            let reserve = Reserve::at(&root);
            if reserve.release() {
                warn!(target: LOG, "{}", reserve.release_notice(&home));
            }
        }
        result
    }
}

impl Holder {
    /// See [`Store::write`].
    pub(super) fn write<T>(
        &self,
        wait: Duration,
        mut work: impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let site = Site::of(&work);
        self.say_notice("write");
        let patience = Patience::new(wait);
        let mut retries = Retries::new(patience);
        loop {
            // The turn ends with each try, so that others can work during a pause.
            let Some(turn) = self.turns().wait_for(patience.left(), Some(site)) else {
                self.turns().log_owner(site);
                return Err(StoreError::WriterInUse);
            };
            self.check(&turn)?;
            let tried = self.with_writer(&turn, "write", |Writer { conn, .. }| {
                Ok(try_write(conn, &mut work))
            })?;
            drop(turn);
            let failure = match tried {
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
                self.check_file()?;
            }
            if self.take_index_out_of_use(&error, patience)? {
                continue;
            }
            if is_file_damage(&error) {
                return Err(self.stop_for_damage(sqlite_message(&error)));
            }
            return Err(error.into());
        }
    }

    /// The change is in the file already. So a problem in this work is only a line in the log.
    fn after_write(&self) {
        let writes = self.writes.fetch_add(1, Ordering::AcqRel) + 1;
        if writes.is_multiple_of(WRITES_PER_CHECKPOINT) {
            self.copy_log_into_file();
        }
        if writes.is_multiple_of(WRITES_PER_MERGE) {
            self.with_open_writer(|Writer { conn, state }| state.index.merge(conn));
        }
    }

    /// Copies what it can without a wait for others. `SQLite` can also wait for all others and empty the log, but that
    /// damaged large files of Hermes.
    pub(super) fn copy_log_into_file(&self) {
        let Some(turn) = self.turns().wait_for(WAIT_FOR_CHECKPOINT, None) else {
            debug!(target: LOG, "WAL checkpoint (PASSIVE) skipped: the writer mutex stayed busy");
            return;
        };
        self.with_open_writer_of(&turn, |Writer { conn, state }| {
            if state.guard.problem().is_some() {
                return;
            }
            state.guard.renew_locks();
            if let Some(damage) = log_header::damage(self.path()) {
                let path = show_path(self.path());
                warn!(target: LOG, "WAL checkpoint (PASSIVE) skipped for {path}: {damage}");
                return;
            }
            match copy_log(conn) {
                Ok((in_log, copied)) if in_log > 0 => {
                    debug!(target: LOG, "WAL checkpoint: {copied}/{in_log} pages checkpointed");
                }
                Ok(_) => {}
                Err(error) => {
                    let error = sqlite_message(&error);
                    warn!(target: LOG, "WAL checkpoint (PASSIVE) failed: {error}");
                }
            }
        });
    }

    /// Saves the messages without the search indexes, if the error is about one of these. Returns `true` if the write can
    /// try again.
    pub(super) fn take_index_out_of_use(
        &self,
        reason: &rusqlite::Error,
        patience: Patience,
    ) -> Result<bool, StoreError> {
        if !is_index_damage(reason) {
            return Ok(false);
        }
        loop {
            // Another store can find damage in the file while this one waits.
            let turn = self.turns().wait(None);
            self.check(&turn)?;
            let left_out = self.with_writer(&turn, "write", |Writer { conn, state }| {
                if !state.index.is_in_use() {
                    return Ok(LeftOut::Before);
                }
                Ok(match SearchIndex::leave_out(conn) {
                    Ok(()) => {
                        state.index.mark_out_of_use(reason);
                        LeftOut::Now
                    }
                    Err(error) => LeftOut::Failed(error),
                })
            })?;
            drop(turn);
            let error = match left_out {
                LeftOut::Now => return Ok(true),
                LeftOut::Before => return Ok(false),
                LeftOut::Failed(error) => error,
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
    }
}

enum LeftOut {
    Now,
    /// The error is about something else then.
    Before,
    Failed(rusqlite::Error),
}

fn try_write<T>(
    conn: &mut Connection,
    work: &mut impl FnMut(&Transaction<'_>) -> Result<T, StoreError>,
) -> Result<T, Failure> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(Failure::Begin)?;
    let result = work(&tx).map_err(Failure::Work)?;
    tx.commit().map_err(|error| Failure::Work(error.into()))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::{path::Path, thread};

    use rusqlite::{Connection, ffi};

    use crate::{StoreOptions, schema::meta, store::health::mark_damaged};

    use super::*;

    fn error(code: i32, text: &str) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(ffi::Error::new(code), Some(text.to_owned()))
    }

    // DISK-002: SQLITE_FULL during a real store transaction releases its process root's reserve.
    #[test]
    fn disk_watchdog_store_releases_the_reserve_on_sqlite_full() {
        const CHILD: &str = "FERRMES_TEST_STORE_FULL_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let folder = tempfile::tempdir().unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "store::write::tests::disk_watchdog_store_releases_the_reserve_on_sqlite_full",
                    "--nocapture",
                ])
                .env("HERMES_HOME", folder.path())
                .env("HOME", folder.path().parent().unwrap())
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let answer: serde_json::Value = serde_json::from_str(include_str!(
                "../../../../tests/gateway/hermes/disk-watchdog.json"
            ))
            .unwrap();
            assert_eq!(
                folder.path().join(crate::disk_space::RESERVE_NAME).exists(),
                answer["store"]["reserve_exists"]
            );
            let expected = answer["reserve"]["released_notice"]
                .as_str()
                .unwrap()
                .replace(
                    "<home>",
                    &format!("~/{}", folder.path().file_name().unwrap().to_str().unwrap()),
                );
            assert_eq!(
                String::from_utf8_lossy(&output.stderr)
                    .matches(&expected)
                    .count(),
                1
            );
            return;
        }
        let log = tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .finish();
        let _log = tracing::subscriber::set_default(log);
        let root = std::path::PathBuf::from(std::env::var_os("HERMES_HOME").unwrap());
        let store = Store::open_alone(&root.join("state.db"), StoreOptions::default()).unwrap();
        store.with_conn(|conn| {
            conn.execute("CREATE TABLE fixture (data BLOB)", [])
                .unwrap();
            let pages: i64 = conn
                .query_one("PRAGMA page_count", [], |row| row.get(0))
                .unwrap();
            conn.pragma_update(None, "max_page_count", pages).unwrap();
        });
        Reserve::at(&root).ensure(1);
        assert!(root.join(crate::disk_space::RESERVE_NAME).exists());
        for _ in 0..2 {
            let result = store.write(|tx| {
                tx.execute("INSERT INTO fixture VALUES (zeroblob(1048576))", [])?;
                Ok(())
            });
            assert_eq!(
                result.unwrap_err().sqlite_problem(),
                Some(SqliteProblem::DiskFull)
            );
        }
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
        let store = Store::open_alone(path, StoreOptions::default()).unwrap();
        store
            .with_conn(|conn| conn.busy_timeout(Duration::ZERO))
            .unwrap();
        let other = Connection::open(path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        (store, other)
    }

    fn is_index_out_of_use(store: &Store) -> bool {
        store
            .with_conn(|conn| meta::has(conn, "fts_stale"))
            .unwrap()
    }

    fn is_index_in_use(store: &Store) -> bool {
        let state = store.with_writer(|writer| Ok(writer.state.index.is_in_use()));
        state.unwrap()
    }

    fn take_index_out_of_use(
        store: &Store,
        reason: &rusqlite::Error,
        patience: Patience,
    ) -> Result<bool, StoreError> {
        store
            .lease()?
            .holder
            .take_index_out_of_use(reason, patience)
    }

    #[test]
    fn the_search_index_goes_out_of_use_after_a_wait() {
        let home = tempfile::tempdir().unwrap();
        let (store, other) = busy_store(&home.path().join("state.db"));
        let damage = error(ffi::SQLITE_CORRUPT_VTAB, "malformed");
        let no_time = Patience::new(Duration::ZERO);
        assert!(!take_index_out_of_use(&store, &damage, no_time).unwrap());
        assert!(is_index_in_use(&store) && !is_index_out_of_use(&store));
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(300));
                drop(other);
            });
            let patience = Patience::new(Duration::from_mins(1));
            assert!(take_index_out_of_use(&store, &damage, patience).unwrap());
        });
        assert!(!is_index_in_use(&store) && is_index_out_of_use(&store));
        // The same error cannot be about the index any more, so the write must not try again.
        assert!(!take_index_out_of_use(&store, &damage, no_time).unwrap());
        assert!(matches!(
            store.write(|_| Err::<(), _>(error(ffi::SQLITE_CORRUPT_VTAB, "malformed").into())),
            Err(StoreError::Sqlite(_))
        ));
    }

    #[test]
    fn a_damaged_file_stops_the_wait_for_the_search_index() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let (store, _other) = busy_store(&path);
        let damage = error(ffi::SQLITE_CORRUPT_VTAB, "malformed");
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                mark_damaged(&path, "another store found it");
            });
            let patience = Patience::new(Duration::from_mins(1));
            assert!(matches!(
                take_index_out_of_use(&store, &damage, patience),
                Err(StoreError::Damaged(_))
            ));
        });
        assert!(is_index_in_use(&store) && !is_index_out_of_use(&store));
    }
}
