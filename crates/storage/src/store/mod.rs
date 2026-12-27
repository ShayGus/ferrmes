//! The open file.

#[cfg(test)]
mod file_cases;
mod guard;
mod health;
mod holder;
mod last_open_error;
pub(crate) mod open;
mod patience;
mod pool;
pub(crate) mod reader;
mod registry;
mod renewal;
mod search;
mod small_values;
pub(crate) mod test_run;
mod turn;
mod write;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError, Weak, atomic::Ordering},
    time::Duration,
};

use rusqlite::Connection;

use crate::{
    SqliteProblem, StoreError, StoreOptions,
    disk_space::{Reserve, process_paths, root_of},
    files::resolved,
    hermes_format::LOG,
    search_index::Place,
};

fn release_on_full(error: &StoreError, home: Option<&Path>) {
    if error.sqlite_problem() != Some(SqliteProblem::DiskFull) {
        return;
    }
    let paths = home
        .map(|home| (root_of(home), home.to_owned()))
        .or_else(process_paths);
    if let Some((root, home)) = paths {
        let reserve = Reserve::at(&root);
        if reserve.release() {
            tracing::warn!(target: LOG, "{}", reserve.release_notice(&home));
        }
    }
}

pub use health::StorageProbe;
pub(crate) use search::SearchPlace;
pub use small_values::SmallValue;

use holder::{Holder, Writer};
use open::WAIT_TO_OPEN;
use turn::Creator;

/// An open `state.db`.
///
/// All stores of one file in a program share its connections, and the last one closes them. Each call waits for the
/// file, so an async program must call it on a thread for blocking work.
#[derive(Debug)]
pub struct Store {
    /// Without links.
    path: PathBuf,
    pub(crate) options: StoreOptions,
    creator: Creator,
    lease: Mutex<Arc<Lease>>,
    /// See [`check_provider`].
    provider: Arc<Mutex<bool>>,
}

/// The part that a [`Store`] has in the open file. Its drop is the close.
#[derive(Debug)]
struct Lease {
    holder: Arc<Holder>,
    /// The [`registry`] counts it.
    is_counted: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.is_counted {
            registry::release(&self.holder);
        }
    }
}

impl Lease {
    fn shared(
        wait: Duration,
        path: &Path,
        options: &StoreOptions,
        creator: Creator,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            holder: registry::acquire(wait, path, options, creator)?,
            is_counted: true,
        })
    }

    /// After an error, the use goes on.
    fn close(&mut self) -> Result<(), StoreError> {
        if self.is_counted {
            registry::close(&self.holder)?;
            self.is_counted = false;
            Ok(())
        } else {
            self.holder.close()
        }
    }
}

/// Refuses storage that nobody made. As `_bind_shared` in `persistence_assembly.py` of Hermes, only the first store of a
/// file looks at the setting. The others use the same file, also after a close of all stores.
///
/// The settings come from the caller and from a disk, so only a store of the same file waits for them.
fn check_provider(path: &Path, options: &StoreOptions) -> Result<Arc<Mutex<bool>>, StoreError> {
    static CHECKED: LazyLock<Mutex<HashMap<PathBuf, Weak<Mutex<bool>>>>> =
        LazyLock::new(Mutex::default);
    let file = resolved(path);
    let mut all = CHECKED.lock().unwrap_or_else(PoisonError::into_inner);
    let known = all.get(&file).and_then(Weak::upgrade);
    let provider = known.unwrap_or_else(|| {
        all.retain(|_, provider| provider.strong_count() > 0);
        let provider = Arc::default();
        all.insert(file, Arc::downgrade(&provider));
        provider
    });
    drop(all);
    let mut is_checked = provider.lock().unwrap_or_else(PoisonError::into_inner);
    if !*is_checked {
        options.check_provider(path)?;
        *is_checked = true;
    }
    drop(is_checked);
    Ok(provider)
}

impl Store {
    /// Opens the database of a home, or makes it. If the file is empty or no database, it moves aside, and a new one
    /// takes its place. Opening an older database upgrades its schema in place. See
    /// [`Self::can_renew_search_index`] for index changes that require a separate call.
    ///
    /// If the program has the file open already, the new store shares it, with the settings of the first one.
    ///
    /// # Errors
    ///
    /// If the file cannot be used, or if a test run opens the real file of the user.
    #[track_caller]
    pub fn open(path: &Path, options: StoreOptions) -> Result<Self, StoreError> {
        Self::open_for(WAIT_TO_OPEN, path, options)
    }

    #[track_caller]
    fn open_for(wait: Duration, path: &Path, options: StoreOptions) -> Result<Self, StoreError> {
        let provider = check_provider(path, &options)?;
        let creator = Creator::here(options.opened_by);
        let lease = Lease::shared(wait, path, &options, creator)?;
        Ok(Self {
            path: lease.holder.path().to_owned(),
            options,
            creator,
            lease: Mutex::new(Arc::new(lease)),
            provider,
        })
    }

    /// A store with connections of its own, as `StoreHolder` of Hermes makes it.
    #[cfg(test)]
    #[track_caller]
    pub(crate) fn open_alone(path: &Path, options: StoreOptions) -> Result<Self, StoreError> {
        Self::open_alone_for(WAIT_TO_OPEN, path, options)
    }

    #[cfg(test)]
    #[track_caller]
    fn open_alone_for(
        wait: Duration,
        path: &Path,
        options: StoreOptions,
    ) -> Result<Self, StoreError> {
        let creator = Creator::here(options.opened_by);
        let holder = Holder::open(wait, path, options.clone(), creator)?;
        Ok(Self {
            path: path.to_owned(),
            options,
            creator,
            lease: Mutex::new(Arc::new(Lease {
                holder: Arc::new(holder),
                is_counted: false,
            })),
            provider: Arc::default(),
        })
    }

    /// The open file for one piece of work. If [`close_all`](Self::close_all) closed it, it opens again.
    fn lease(&self) -> Result<Arc<Lease>, StoreError> {
        let mut lease = self.lease.lock().unwrap_or_else(PoisonError::into_inner);
        if lease.is_counted && !lease.holder.is_shared() {
            let fresh = Lease::shared(WAIT_TO_OPEN, &self.path, &self.options, self.creator)?;
            // One warning is enough for all users of the closed file.
            if lease.holder.was_stopped.swap(false, Ordering::AcqRel) {
                fresh.holder.has_notice.store(true, Ordering::Release);
            }
            *lease = Arc::new(fresh);
        }
        Ok(Arc::clone(&lease))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Does work that only reads. The work can run more than one time.
    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.lease()?.holder.read(None, work)
    }

    /// The same for a read that Hermes does with `_read_ctx`: no second try, and a damaged file is only the error of
    /// this read.
    fn read_once<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.lease()?.holder.read_once(None, work)
    }

    /// Does work with the connection that writes, outside of a transaction.
    fn with_writer<T>(
        &self,
        work: impl FnOnce(Writer<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.lease()?.holder.with_free_writer("write", work)
    }

    /// Work with the connection that writes, for a look or a change that has no function of its own.
    #[cfg(test)]
    pub(crate) fn with_conn<T>(&self, work: impl FnOnce(&Connection) -> T) -> T {
        self.with_writer(|writer| Ok(work(writer.conn))).unwrap()
    }

    /// Why the last open of a file failed in this program, also after a later one that worked. It starts with the name
    /// of the exception of Hermes. A check that says itself why it failed leaves no reason here.
    #[must_use]
    pub fn last_open_error() -> Option<String> {
        last_open_error::get()
    }

    /// Makes damaged search indexes again. Call it from time to time in a program that runs for days: the store takes a
    /// damaged index out of use, and an open repairs it only when no other program uses the file.
    ///
    /// Most calls do nothing, because the store waits between two tries. Returns `true` if the indexes work again.
    pub fn retry_search_index(&mut self) -> bool {
        let Ok(lease) = self.lease() else {
            return false;
        };
        let place = Place {
            database: &self.path,
            hermes_home: self.options.home.as_deref(),
        };
        let retried = lease.holder.with_open_writer(|Writer { conn, state }| {
            let is_safe = state.guard.problem().is_none();
            state.index.retry(conn, place, is_safe)
        });
        retried.unwrap_or(false)
    }

    /// Ends the use of the file. A drop does the same. The last store of a file closes it, and the log has the reason for
    /// a problem then.
    ///
    /// # Errors
    ///
    /// If somebody deleted the write-ahead log while a store had it open, and the store cannot save it. The log has
    /// messages that are nowhere else, and it goes away with the last store. So this store comes back, for another try.
    /// Only the last user of the file gets this error.
    pub fn close(self) -> Result<(), (Box<Self>, StoreError)> {
        let Self {
            path,
            options,
            creator,
            lease,
            provider,
        } = self;
        let lease = lease.into_inner().unwrap_or_else(PoisonError::into_inner);
        // A reader of this store can have the same lease. Then the reader is the last one.
        let Some(mut lease) = Arc::into_inner(lease) else {
            return Ok(());
        };
        lease.close().map_err(|error| {
            let store = Self {
                path,
                options,
                creator,
                lease: Mutex::new(Arc::new(lease)),
                provider,
            };
            (Box::new(store), error)
        })
    }

    /// Closes all files of this program, for its end. Returns how many.
    ///
    /// A store that somebody still uses opens its file again, and the log says so.
    #[expect(
        clippy::must_use_candidate,
        reason = "the close is the point, not the number"
    )]
    pub fn close_all() -> usize {
        registry::close_all()
    }

    /// Closes all files in this folder, so that somebody can delete or replace it. Returns how many were open.
    ///
    /// A store that somebody still uses opens its file again at its next use.
    #[expect(
        clippy::must_use_candidate,
        reason = "the close is the point, not the number"
    )]
    pub fn close_all_in(folder: &Path) -> usize {
        registry::close_all_in(folder)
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
            .with_conn(|conn| conn.pragma_query_value(None, name, |row| row.get(0)))
            .unwrap()
    }

    #[test]
    fn new_and_reopened_connections_have_the_hermes_wal_settings() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || Store::open_alone(&path, StoreOptions::default()).unwrap();
        // The first one stays open. A close deletes the log, and a program that another test starts at this moment has a
        // copy of the open files. So the next open would see a deleted log that is in use.
        for store in [open(), open()] {
            store
                .with_conn(|conn| conn.busy_timeout(Duration::from_millis(321)))
                .unwrap();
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
        let mut store = Store::open_alone(&path, options).unwrap();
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
        let store = Store::open_alone(&path, options).unwrap();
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
        let mut store = Store::open_alone(&path, StoreOptions::default()).unwrap();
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
        let store = Store::open_alone(&path, StoreOptions::default()).unwrap();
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
        let mut store = Store::open_alone(&path, StoreOptions::default()).unwrap();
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
