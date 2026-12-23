//! The database of a home: `state.db`, in the form of Hermes v1.0.8.
//!
//! The chats, their messages and the messages that wait are in this file. Hermes reads what this gateway
//! writes, and this gateway reads what Hermes wrote. One thread does all the work with the file, one job after
//! the other. Each start of a gateway counts one more in the file, and a gateway whose number is old can
//! change nothing.

pub(super) mod chats;
pub(super) mod queue;
pub(super) mod transcript;

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::Utc;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::json;
use tokio::fs::OpenOptions;
use tokio_rusqlite::Connection;
use uuid::Uuid;

use super::ids::{Epoch, InstanceId, random_hex};

const SCHEMA: &str = include_str!("schema.sql");
/// The version of the tables that Hermes v1.0.8 makes.
const SCHEMA_VERSION: i64 = 35;
/// How long a job waits for another program that writes to the file, as in Hermes.
const WAIT_FOR_OTHERS: Duration = Duration::from_secs(20);
/// Hermes writes a mark with this name for each kind of data that an older program cannot read.
const FEATURE_MARK: &str = "state_compat.feature.v1.";
const WRITER: &str = "state_compat.writer.v1";
/// The name of the program that wrote the file last. The digits come from the names of the features.
const WRITER_VERSION: &str = "state-35+4a762afe";
/// The kinds of data that Hermes v1.0.8 knows.
const FEATURES: [&str; 10] = [
    "admission_pending",
    "admission_unknown",
    "async_delegation",
    "deferred_pick",
    "queued_replacement",
    "resumable_subagent",
    "terminal_worker",
    "viewer_close",
    "worker_execution",
    "worker_receipt",
];

#[derive(Debug, thiserror::Error)]
pub(super) enum StoreError {
    #[error("cannot make {path}", path = .path.display())]
    Create { path: PathBuf, source: io::Error },
    #[error("cannot open {path}", path = .path.display())]
    Open {
        path: PathBuf,
        source: rusqlite::Error,
    },
    #[error(
        "state.db has the older form {0}. Start Hermes v1.0.8 one time with this home, and it changes the file"
    )]
    TooOld(i64),
    #[error("state.db has data that only a newer Hermes can read: {0}")]
    TooNew(String),
    #[error("state.db does not work")]
    Sqlite(#[from] rusqlite::Error),
    #[error("state.db has a text that is not JSON")]
    Json(#[from] serde_json::Error),
    #[error("another gateway uses state.db now")]
    StaleEpoch,
    #[error("state.db is closed")]
    Closed,
}

impl StoreError {
    /// Whether the same job can work a moment later, for example because another program holds the file.
    pub(super) fn can_pass(&self) -> bool {
        matches!(self, Self::Sqlite(_))
    }
}

pub(super) struct Store {
    base: Connection,
    epoch: Epoch,
}

impl Store {
    /// Opens the database of a home, or makes it. From now on, no older gateway can change it.
    pub(super) async fn open(home: &Path, instance: &InstanceId) -> Result<Self, StoreError> {
        let path = home.join("state.db");
        // The chats are private, so nobody else can read the file from its first moment.
        let made = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)
            .await;
        if let Err(source) = made {
            return Err(StoreError::Create { path, source });
        }
        let base = match Connection::open(&path).await {
            Ok(base) => base,
            Err(source) => return Err(StoreError::Open { path, source }),
        };
        let instance = instance.clone();
        let epoch = base
            .call(move |base| -> Result<Epoch, StoreError> {
                base.busy_timeout(WAIT_FOR_OTHERS)?;
                base.pragma_update(None, "journal_mode", "wal")?;
                base.pragma_update(None, "foreign_keys", true)?;
                let change = base.transaction_with_behavior(TransactionBehavior::Immediate)?;
                if !change.table_exists(None, "schema_version")? {
                    make_tables(&change)?;
                }
                check_form(&change)?;
                let epoch = take_over(&change, &instance)?;
                change.commit()?;
                Ok(epoch)
            })
            .await
            .map_err(error)?;
        Ok(Self { base, epoch })
    }

    pub(super) fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Does a job that changes the file. All of its changes stay, or none of them.
    pub(super) async fn write<T, E>(
        &self,
        job: impl FnOnce(&Transaction<'_>) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<StoreError> + Send + 'static,
    {
        let epoch = self.epoch;
        self.job(TransactionBehavior::Immediate, move |change| {
            let now: Epoch = change
                .query_row("SELECT epoch FROM runtime_epoch", [], |row| row.get(0))
                .map_err(StoreError::from)?;
            if now != epoch {
                return Err(StoreError::StaleEpoch.into());
            }
            job(change)
        })
        .await
    }

    /// Does a job that only reads. It sees the file as it is at one moment.
    pub(super) async fn read<T, E>(
        &self,
        job: impl FnOnce(&Transaction<'_>) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<StoreError> + Send + 'static,
    {
        self.job(TransactionBehavior::Deferred, job).await
    }

    async fn job<T, E>(
        &self,
        behavior: TransactionBehavior,
        job: impl FnOnce(&Transaction<'_>) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<StoreError> + Send + 'static,
    {
        self.base
            .call(move |base| {
                let transaction = base
                    .transaction_with_behavior(behavior)
                    .map_err(StoreError::from)?;
                let done = job(&transaction)?;
                transaction.commit().map_err(StoreError::from)?;
                Ok(done)
            })
            .await
            .map_err(error)
    }
}

fn error<E: From<StoreError>>(error: tokio_rusqlite::Error<E>) -> E {
    match error {
        tokio_rusqlite::Error::Error(error) => error,
        _ => StoreError::Closed.into(),
    }
}

/// Fills a new file as Hermes does.
fn make_tables(change: &Transaction<'_>) -> Result<(), StoreError> {
    change.execute_batch(SCHEMA)?;
    change.execute("INSERT INTO schema_version VALUES (?)", [SCHEMA_VERSION])?;
    let generation = random_hex();
    for (name, value) in [
        ("store_instance_id", Uuid::new_v4().to_string()),
        ("store_created_at_utc", Utc::now().to_rfc3339()),
        // Hermes repairs older files one time. A new file needs no repair.
        ("message_uid_backfill", "1".to_owned()),
        ("legacy_refusal_repair", "1".to_owned()),
        ("fts_storage_version", "3".to_owned()),
        ("db_file_generation", generation.clone()),
    ] {
        set_meta(change, name, &value)?;
    }
    // Hermes sees by this number that the file is still the same one.
    let mark = i64::from_str_radix(&generation[..8], 16).unwrap_or_default() & 0x7FFF_FFFF;
    change.pragma_update(None, "application_id", mark.max(1))?;
    Ok(())
}

/// Refuses a file that this port cannot read.
fn check_form(change: &Transaction<'_>) -> Result<(), StoreError> {
    let version: i64 = change.query_row("SELECT MAX(version) FROM schema_version", [], |row| {
        row.get(0)
    })?;
    if version < SCHEMA_VERSION {
        return Err(StoreError::TooOld(version));
    }
    let mut marks = change.prepare("SELECT key FROM state_meta WHERE key GLOB ? || '*'")?;
    for mark in marks.query_map([FEATURE_MARK], |row| row.get::<_, String>(0))? {
        let feature = mark?.split_off(FEATURE_MARK.len());
        if !FEATURES.contains(&feature.as_str()) {
            return Err(StoreError::TooNew(feature));
        }
    }
    Ok(())
}

/// Starts the time of this gateway. A turn of an older gateway that did not end is lost, and nobody knows
/// what it did.
fn take_over(change: &Transaction<'_>, instance: &InstanceId) -> Result<Epoch, StoreError> {
    let writer = json!({
        "features": FEATURES, "schema_version": SCHEMA_VERSION, "version": WRITER_VERSION,
    });
    set_meta(change, WRITER, &writer.to_string())?;
    let epoch = change.query_row(
        "INSERT INTO runtime_epoch VALUES (1, 1, ?1)
         ON CONFLICT DO UPDATE SET epoch = epoch + 1, instance_id = ?1 RETURNING epoch",
        [instance],
        |row| row.get(0),
    )?;
    queue::give_up_lost_turns(change, epoch)?;
    Ok(epoch)
}

/// Reads a value that has only a name.
fn meta(base: &rusqlite::Connection, name: &str) -> rusqlite::Result<Option<String>> {
    base.prepare_cached("SELECT value FROM state_meta WHERE key = ?")?
        .query_row([name], |row| row.get(0))
        .optional()
        .map(Option::flatten)
}

fn set_meta(change: &Transaction<'_>, name: &str, value: &str) -> rusqlite::Result<()> {
    change
        .prepare_cached(
            "INSERT INTO state_meta VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
        )?
        .execute(params![name, value])?;
    Ok(())
}
