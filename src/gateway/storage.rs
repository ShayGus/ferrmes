//! `state.db` for the tasks of the gateway.
//!
//! One connection writes, one change after the other. A few more connections read, so that a chat opens while another
//! one waits for the disk.

use std::{path::PathBuf, sync::Arc};

use ferrmes_storage::{Reader, SqliteProblem, Store, StoreError, StoreOptions};
use tokio::{sync::Mutex, task::spawn_blocking};

const READERS: usize = 4;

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

    /// Whether the same work can succeed later without a restart.
    pub(super) fn can_pass(&self) -> bool {
        match self {
            Self::Store(StoreError::Locked | StoreError::WriteLocked { .. }) => true,
            Self::Store(error) => matches!(
                error.sqlite_problem(),
                Some(
                    SqliteProblem::DiskFull
                        | SqliteProblem::Busy
                        | SqliteProblem::DiskError
                        | SqliteProblem::CannotOpen
                        | SqliteProblem::Permanent
                )
            ),
            Self::Closed | Self::Task(_) => false,
        }
    }

    /// The name of Hermes for the reason why it could not save an answer (`classify_persistence_error`).
    pub(super) fn cause(&self) -> &'static str {
        let Self::Store(error) = self else {
            return "unknown";
        };
        match error {
            StoreError::Locked | StoreError::WriteLocked { .. } => "locked",
            StoreError::Damaged(_) => "corrupt",
            StoreError::Replaced => "replaced",
            StoreError::LogLost => "deleted_wal",
            StoreError::NoSession(_) => "session_row_missing",
            StoreError::ClosedByCompression(_) => "compression_closed",
            error => match error.sqlite_problem() {
                Some(SqliteProblem::DiskFull | SqliteProblem::DiskError) => "disk",
                Some(SqliteProblem::DamagedIndex) => "fts_index",
                Some(SqliteProblem::Damaged | SqliteProblem::DamagedSchema) => "corrupt",
                Some(SqliteProblem::Permanent) => match error.to_string().as_str() {
                    "attempt to write a readonly database" => "disk",
                    "FOREIGN KEY constraint failed" => "session_row_missing",
                    _ => "unknown",
                },
                _ => "unknown",
            },
        }
    }
}

/// Closed connections are `None`.
pub(super) struct Storage {
    writer: Arc<Mutex<Option<Store>>>,
    readers: Vec<Arc<Mutex<Option<Reader>>>>,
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
        let readers = readers.into_iter();
        Ok(Self {
            writer: Arc::new(Mutex::new(Some(store))),
            readers: readers
                .map(|reader| Arc::new(Mutex::new(Some(reader))))
                .collect(),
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
        let mut readers = self.readers.iter();
        let free = readers.find_map(|reader| Arc::clone(reader).try_lock_owned().ok());
        let reader = if let Some(reader) = free {
            reader
        } else {
            let any = &self.readers[fastrand::usize(..self.readers.len())];
            Arc::clone(any).lock_owned().await
        };
        spawn_blocking(move || {
            let reader = reader.as_ref().ok_or(StorageError::Closed)?;
            Ok(work(reader)?)
        })
        .await?
    }

    /// Closes the file after the work that runs. Later work gets an error.
    pub(super) async fn close(&self) {
        for reader in &self.readers {
            reader.lock().await.take();
        }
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

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use super::*;

    /// The causes come from `classify_persistence_error` of Hermes, for the errors of Python with these codes and texts.
    #[test]
    fn an_error_has_the_cause_of_hermes() {
        for (code, text, cause) in [
            (13, "database or disk is full", "disk"),
            (10, "disk I/O error", "disk"),
            (5, "database is locked", "locked"),
            (8, "attempt to write a readonly database", "disk"),
            (11, "database disk image is malformed", "corrupt"),
            (26, "file is not a database", "corrupt"),
            (267, "database disk image is malformed", "fts_index"),
            (14, "unable to open database file", "unknown"),
            (787, "FOREIGN KEY constraint failed", "session_row_missing"),
            (1, "no such table: messages", "unknown"),
            (1811, "no room", "unknown"),
            (1, "malformed JSON", "corrupt"),
            (101, "no more rows available", "unknown"),
        ] {
            let error = ffi::Error::new(code);
            let error = rusqlite::Error::SqliteFailure(error, Some(text.to_owned()));
            let error = StorageError::from(StoreError::from(error));
            assert_eq!(error.cause(), cause, "{code} {text}");
            assert_eq!(error.is_disk_full(), code == 13, "{text}");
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
            assert!(!error.can_pass());
        }
    }
}
