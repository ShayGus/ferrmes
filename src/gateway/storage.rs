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
                Some(SqliteProblem::Busy) => "locked",
                Some(SqliteProblem::DamagedIndex) => "fts_index",
                Some(SqliteProblem::Damaged | SqliteProblem::DamagedSchema) => "corrupt",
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
