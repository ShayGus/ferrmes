//! Checks, repairs and converts a `state.db` that no store of this program has open.
//!
//! An open changes the file, and a damaged file has no open. So these commands work with the file itself. The rules and
//! the texts are those of `persistence/sqlite/admin/` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

mod journal;
mod statistics;
mod usage;

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::{
    StoreError, StoreOptions,
    files::live::LiveConnection,
    repair::{self, Report},
};

pub use journal::{Journal, JournalError};
pub use statistics::{Statistics, WaitingRebuild};

/// The file is large, and to look at a copy of it takes long.
const LARGE: u64 = 1 << 30;

/// The answer of a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    Works,
    Damaged(String),
    /// The check itself did not work. This says nothing about the file.
    Unknown(String),
    /// Another program uses the file, and it is too large for a check of a copy.
    Skipped,
}

/// What a repair did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repair {
    /// How the file came to work, or why it does not.
    pub outcome: Result<&'static str, String>,
    pub backup: Option<PathBuf>,
}

impl From<Report> for Repair {
    fn from(report: Report) -> Self {
        Self {
            outcome: report
                .strategy
                .ok_or_else(|| report.error.unwrap_or_default()),
            backup: report.backup,
        }
    }
}

/// The file of one profile. Each call opens it again.
#[derive(Clone, Debug)]
pub struct StoreAdmin {
    path: PathBuf,
    options: StoreOptions,
}

impl StoreAdmin {
    /// # Errors
    ///
    /// If the settings name another program for the chats. Then nothing may touch the file.
    pub fn new(path: PathBuf, options: StoreOptions) -> Result<Self, StoreError> {
        options.check_provider(&path)?;
        Ok(Self { path, options })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Also writes a message for a test, and takes it back.
    ///
    /// # Errors
    ///
    /// If this program cannot open the file, for example a folder. That is no damage, and a repair does not help.
    pub fn health(&self) -> Result<Health, StoreError> {
        repair::try_open(&self.path)?;
        Ok(repair::check(&self.path).into())
    }

    /// The same, but a file that another program uses is not touched. Then this looks at a copy. `must_look` also copies
    /// a large file.
    ///
    /// # Errors
    ///
    /// If nobody can copy the file.
    pub fn health_beside_others(&self, must_look: bool) -> Result<Health, StoreError> {
        if !self.is_in_use() {
            return self.health();
        }
        let file_error = |source| StoreError::File {
            path: self.path.clone(),
            source,
        };
        if !must_look && self.path.metadata().map_err(file_error)?.len() > LARGE {
            return Ok(Health::Skipped);
        }
        let folder = TempDir::new().map_err(file_error)?;
        let copy = folder.path().join("state.db");
        let from = LiveConnection::read_only(&self.path)?;
        from.busy_timeout(std::time::Duration::from_secs(1))?;
        repair::copy_to(&self.path, &from, &copy)?;
        Ok(repair::check(&copy).into())
    }

    /// Whether the damage is outside the search indexes.
    #[must_use]
    pub fn has_structural_damage(&self) -> bool {
        repair::has_structural_damage(&self.path)
    }

    /// The first table or column that a file of an older Hermes does not have.
    ///
    /// # Errors
    ///
    /// If nobody can read the file.
    pub fn missing_part(&self) -> Result<Option<String>, StoreError> {
        repair::missing_part(&self.path)
    }

    /// Repairs a copy, and puts it back into the file only if it works.
    #[must_use]
    pub fn repair(&self, with_backup: bool) -> Repair {
        repair::repair_now(&self.path, &self.options, with_backup).into()
    }

    /// Adds what [`missing_part`](Self::missing_part) finds. The chats stay as they are.
    #[must_use]
    pub fn add_missing_parts(&self, with_backup: bool) -> Repair {
        repair::add_missing_parts(&self.path, &self.options, with_backup).into()
    }

    /// The number of all chats.
    ///
    /// # Errors
    ///
    /// If nobody can read the file.
    pub fn session_count(&self) -> Result<i64, StoreError> {
        let conn = LiveConnection::read_only(&self.path)?;
        Ok(conn.query_one("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?)
    }

    /// Copies the write-ahead log into the file, while no other program can use it.
    ///
    /// # Errors
    ///
    /// The outer error says that another program uses the file. The inner one is an error of the copy.
    pub fn copy_log(&self) -> Result<Result<(), StoreError>, StoreError> {
        let conn = repair::connect_alone(&self.path, "BEGIN EXCLUSIVE")?;
        let copied = conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
        Ok(copied.map_err(Into::into))
    }
}

impl From<repair::Health> for Health {
    fn from(health: repair::Health) -> Self {
        match health {
            repair::Health::Works => Self::Works,
            repair::Health::Damaged { reason, .. } => Self::Damaged(reason),
            repair::Health::Unknown(reason) => Self::Unknown(reason),
        }
    }
}
