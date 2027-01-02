//! `state.db` for the tasks of the gateway.
//!
//! One change is written after the other. A few readers work at the same time, so that a chat opens while another one
//! waits for the disk.

use std::{
    mem,
    path::PathBuf,
    sync::{Arc, PoisonError},
};

use ferrmes_storage::{Reader, SqliteProblem, Store, StoreError, StoreOptions, cause_in, str_repr};
use ferrmes_tools::{BoxFuture, ChatChange, ChatWriter};
use tokio::{
    sync::{Mutex, Semaphore},
    task::spawn_blocking,
};

const READERS: u32 = 4;

/// Why the gateway cannot use the file.
#[derive(Debug, thiserror::Error)]
pub(super) enum StorageError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("Cannot operate on a closed database.")]
    Closed,
    #[error("the work with the file stopped")]
    Task(#[from] tokio::task::JoinError),
}

/// Whether the error with this name can go away by itself.
pub(super) fn passes(name: &str) -> bool {
    matches!(
        name,
        "DiskFull"
            | "PermanentStoreError"
            | "StoreContention"
            | "StoreUnavailable"
            | "TransientStoreError"
    )
}

impl StorageError {
    pub(super) fn is_disk_full(&self) -> bool {
        matches!(self, Self::Store(error) if error.sqlite_problem() == Some(SqliteProblem::DiskFull))
    }

    /// Whether the chat does not exist, or not any more.
    pub(super) fn is_no_chat(&self) -> bool {
        matches!(
            self,
            Self::Store(StoreError::NoSession(_) | StoreError::Retired(_))
        )
    }

    /// Whether a turn waits until the file takes its start.
    pub(super) fn can_pass(&self) -> bool {
        self.exception().is_some_and(passes)
    }

    /// Returns the Hermes-verbatim log message (`ferrmes-3fk`), while `Display` renders the
    /// ferrmes-branded user-facing message.
    pub(super) fn log_message(&self) -> String {
        match self {
            Self::Store(error) => error.log_message(),
            other => other.to_string(),
        }
    }

    /// The error of Hermes for a file that does not work, as Python writes it into a log. `None` if the file works, and
    /// the chat does not take the change.
    pub(super) fn repr(&self) -> Option<String> {
        let log_msg = self.log_message();
        let text = str_repr(log_msg.as_str());
        self.exception().map(|name| format!("{name}({text})"))
    }

    /// The name of that error.
    pub(super) fn exception(&self) -> Option<&'static str> {
        let error = match self {
            Self::Store(error) => error,
            Self::Closed => return Some("PermanentStoreError"),
            Self::Task(_) => return None,
        };
        let name = match error {
            StoreError::Damaged(_) | StoreError::ReopenRefused(..) => "StoreQuarantined",
            StoreError::Replaced => "StoreReplaced",
            StoreError::LogLost => "DeletedWalGeneration",
            error => match error.sqlite_problem()? {
                SqliteProblem::DiskFull => "DiskFull",
                SqliteProblem::Busy => "StoreContention",
                SqliteProblem::DiskError => "TransientStoreError",
                SqliteProblem::DamagedIndex => "SearchIndexCorrupt",
                SqliteProblem::DamagedSchema => "MalformedSchema",
                SqliteProblem::Damaged => "CorruptStoreError",
                SqliteProblem::CannotOpen => "StoreUnavailable",
                SqliteProblem::Permanent => "PermanentStoreError",
            },
        };
        Some(name)
    }

    /// The name of Hermes for the reason why it could not save an answer (`classify_persistence_error`).
    pub(super) fn cause(&self) -> &'static str {
        let Self::Store(error) = self else {
            return "unknown";
        };
        match error {
            StoreError::Damaged(_) | StoreError::ReopenRefused(..) => "corrupt",
            StoreError::Replaced => "replaced",
            StoreError::LogLost => "deleted_wal",
            StoreError::NoSession(_) => "session_row_missing",
            StoreError::ClosedByCompression { .. } => "compression_closed",
            error => match error.sqlite_problem() {
                None => "unknown",
                Some(SqliteProblem::DiskFull | SqliteProblem::DiskError) => "disk",
                Some(SqliteProblem::Busy) => "locked",
                Some(SqliteProblem::DamagedIndex) => "fts_index",
                Some(SqliteProblem::Damaged | SqliteProblem::DamagedSchema) => "corrupt",
                Some(SqliteProblem::CannotOpen | SqliteProblem::Permanent) => {
                    cause_in(&error.to_string())
                }
            },
        }
    }
}

pub(super) struct Storage {
    /// `None` after the close.
    writer: Arc<Mutex<Option<Store>>>,
    /// The readers that nobody uses now. Each one has a permit in `free`.
    readers: Arc<std::sync::Mutex<Vec<Reader>>>,
    free: Arc<Semaphore>,
}

impl Storage {
    pub(super) async fn open(path: PathBuf, options: StoreOptions) -> Result<Self, StorageError> {
        let open = move || -> Result<_, StoreError> {
            let store = Store::open(&path, options)?;
            let readers = (0..READERS).map(|_| store.reader());
            let readers = readers.collect::<Result<Vec<_>, _>>()?;
            Ok((store, readers))
        };
        let (store, readers) = spawn_blocking(open).await??;
        Ok(Self {
            writer: Arc::new(Mutex::new(Some(store))),
            free: Arc::new(Semaphore::new(readers.len())),
            readers: Arc::new(std::sync::Mutex::new(readers)),
        })
    }

    pub(super) async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StorageError> {
        let mut writer = Arc::clone(&self.writer).lock_owned().await;
        spawn_blocking(move || {
            let store = writer.as_mut().ok_or(StorageError::Closed)?;
            Ok(work(store)?)
        })
        .await?
    }

    pub(super) async fn read<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Reader) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StorageError> {
        let permit = Arc::clone(&self.free).acquire_owned().await;
        let permit = permit.map_err(|_| StorageError::Closed)?;
        let readers = Arc::clone(&self.readers);
        spawn_blocking(move || {
            let readers = || readers.lock().unwrap_or_else(PoisonError::into_inner);
            let reader = readers().pop().ok_or(StorageError::Closed)?;
            let result = work(&reader);
            readers().push(reader);
            // The next one takes the reader that is there now.
            drop(permit);
            Ok(result?)
        })
        .await?
    }

    /// Closes the file after the work that runs. Later work gets an error.
    pub(super) async fn close(&self) {
        let all = self.free.acquire_many(READERS).await;
        self.free.close();
        drop(all);
        let readers = mem::take(&mut *self.readers.lock().unwrap_or_else(PoisonError::into_inner));
        drop(readers);
        let Some(store) = self.writer.lock().await.take() else {
            return;
        };
        // The log has the reason for a problem. The drop of the store tries one more time.
        if let Err(error) = spawn_blocking(move || store.close().map_err(|(_, error)| error)).await
        {
            tracing::error!(target: "gateway.run", "Closing the session store failed: {error}");
        }
    }
}

impl ChatWriter for Storage {
    fn write(self: Arc<Self>, change: ChatChange) -> BoxFuture<'static, Result<(), StoreError>> {
        Box::pin(async move {
            let written = Self::write(&self, change).await;
            written.map_err(|problem| match problem {
                StorageError::Store(error) => error,
                problem => StoreError::NotWritable(problem.to_string()),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rusqlite::ffi;
    use tokio::{
        sync::{mpsc, oneshot},
        time::timeout,
    };

    use super::*;

    /// The answers come from `_store_error` and `classify_persistence_error` of Hermes, for the errors of Python with
    /// these codes and texts.
    #[test]
    fn an_error_is_the_one_of_hermes() {
        for (code, name, text, cause) in [
            (13, "DiskFull", "database or disk is full", "disk"),
            (10, "TransientStoreError", "disk I/O error", "disk"),
            (5, "StoreContention", "database is locked", "locked"),
            (
                8,
                "PermanentStoreError",
                "attempt to write a readonly database",
                "disk",
            ),
            (
                11,
                "CorruptStoreError",
                "database disk image is malformed",
                "corrupt",
            ),
            (
                11,
                "MalformedSchema",
                "malformed database schema (x)",
                "corrupt",
            ),
            (26, "CorruptStoreError", "file is not a database", "corrupt"),
            (
                267,
                "SearchIndexCorrupt",
                "database disk image is malformed",
                "fts_index",
            ),
            (
                14,
                "StoreUnavailable",
                "unable to open database file",
                "unknown",
            ),
            (
                787,
                "PermanentStoreError",
                "FOREIGN KEY constraint failed",
                "session_row_missing",
            ),
            (
                1,
                "PermanentStoreError",
                "no such table: messages",
                "unknown",
            ),
            (1811, "PermanentStoreError", "no room", "unknown"),
            (1, "CorruptStoreError", "malformed JSON", "corrupt"),
            (101, "StoreContention", "no more rows available", "locked"),
        ] {
            let error = ffi::Error::new(code);
            let error = rusqlite::Error::SqliteFailure(error, Some(text.to_owned()));
            let error = StorageError::from(StoreError::from(error));
            assert_eq!(error.repr().unwrap(), format!("{name}('{text}')"));
            assert_eq!(error.cause(), cause, "{code} {text}");
            assert_eq!(error.is_disk_full(), code == 13, "{text}");
            let is_damage = ["corrupt", "fts_index"].contains(&cause);
            assert_eq!(error.can_pass(), !is_damage, "{text}");
        }
    }

    /// The answers come from `classify_persistence_error` of Hermes. A trigger can give an error any text.
    #[test]
    fn the_text_of_an_error_names_its_cause() {
        for (text, cause) in [
            ("Read-only filesystem", "disk"),
            ("readonly", "disk"),
            ("a disk", "disk"),
            ("database busy", "locked"),
            ("database is locked", "locked"),
            ("locked: foreign key constraint failed", "locked"),
            (
                "foreign key constraint failed on a disk",
                "session_row_missing",
            ),
            ("turn lease lost", "turn_lease"),
            ("closed by compression", "compression_closed"),
            ("being compressed, database is locked", "compression"),
            ("compression lease", "compression"),
            ("deleted state.db-wal", "deleted_wal"),
            ("deleted state.db-shm", "deleted_wal"),
            ("was replaced underneath, locked", "replaced"),
        ] {
            let error = ffi::Error::new(ffi::SQLITE_CONSTRAINT_TRIGGER);
            let error = rusqlite::Error::SqliteFailure(error, Some(text.to_owned()));
            let error = StorageError::from(StoreError::from(error));
            assert_eq!(error.exception(), Some("PermanentStoreError"), "{text}");
            assert_eq!(error.cause(), cause, "{text}");
        }
    }

    /// The names come from `translated` of Hermes.
    #[test]
    fn a_turn_does_not_wait_for_a_file_that_is_lost() {
        for (error, name) in [
            (StoreError::Damaged(String::new()), "StoreQuarantined('"),
            (StoreError::Replaced, "StoreReplaced('"),
            (StoreError::LogLost, "DeletedWalGeneration('"),
        ] {
            let error = StorageError::from(error);
            assert!(error.repr().unwrap().starts_with(name), "{error}");
            assert!(!error.can_pass(), "{error}");
        }
    }

    /// Then the gateway has another reason to stop the chat.
    #[test]
    fn a_chat_that_is_away_is_no_problem_of_the_file() {
        let chat = "a".to_owned().try_into().unwrap();
        let error = StorageError::from(StoreError::NoSession(chat));
        assert_eq!(error.repr(), None);
        assert!(!error.can_pass());
    }

    /// As in Hermes, a read does not wait for one certain reader.
    #[tokio::test]
    async fn a_read_takes_the_first_reader_that_is_free() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let storage = Storage::open(path, StoreOptions::default()).await.unwrap();
        let storage = Arc::new(storage);
        // The gateway has four readers (ferrmes-mma.19).
        for first in 0..4 {
            let (began, mut begins) = mpsc::unbounded_channel();
            let mut slow = Vec::new();
            for _ in 0..4 {
                let (end, ends) = oneshot::channel::<()>();
                let (storage, began) = (Arc::clone(&storage), began.clone());
                slow.push(end);
                tokio::spawn(async move {
                    let read = storage.read(move |_| {
                        began.send(()).unwrap();
                        ends.blocking_recv().ok();
                        Ok(())
                    });
                    read.await.unwrap();
                });
                let start = timeout(Duration::from_secs(20), begins.recv());
                start.await.unwrap().unwrap();
            }
            let next = timeout(Duration::from_millis(20), storage.read(|_| Ok(())));
            assert!(next.await.is_err());
            drop(slow.swap_remove(first));
            let next = timeout(Duration::from_secs(20), storage.read(|_| Ok(())));
            next.await.unwrap().unwrap();
        }
    }

    #[tokio::test]
    async fn work_after_the_close_gets_an_error() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let storage = Storage::open(path, StoreOptions::default()).await.unwrap();
        storage.close().await;
        let read = storage.read(|_| Ok(())).await.unwrap_err();
        let write = storage.write(|_| Ok(())).await.unwrap_err();
        for error in [read, write] {
            assert_eq!(error.to_string(), "Cannot operate on a closed database.");
            assert_eq!(error.exception(), Some("PermanentStoreError"));
        }
    }
}
