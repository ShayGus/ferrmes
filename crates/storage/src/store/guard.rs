//! Stops the store when its file is not the one that it opened, or when the file is damaged.
//!
//! A write into such a file makes the damage larger. So the first problem ends all writes of this store, and a new open
//! is the only way back.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, config::DbConfig};
use tracing::{error, warn};

use crate::{
    StoreError,
    error::{LOG_LOST_LOG, REPLACED, sqlite_message},
    files::{
        FileId, SideFiles,
        header::file_number,
        log_header,
        range_locks::RangeLocks,
        rescue::{self, Moment},
    },
    hermes_format::{LOG, show_path},
    holders::holds_deleted_log,
};

use super::health::{known_damage, mark_damaged};

#[derive(Debug)]
pub(super) struct Guard {
    path: PathBuf,
    /// The file that the store opened.
    file: Option<FileId>,
    /// The number in the header of the file. A copy over the file keeps the [`FileId`], but not this number.
    number: Option<u32>,
    /// The files of the log, when the store saw them first.
    side_files: SideFiles,
    range_locks: RangeLocks,
    uses_log: bool,
    is_replaced: bool,
    is_log_lost: bool,
    damage: Option<String>,
    /// Where the lost log is now.
    rescued: Option<PathBuf>,
}

impl Guard {
    /// `number` is the one that the connection sees. The header can still have none, because the log has it.
    pub(super) fn new(path: &Path, number: Option<u32>, uses_log: bool) -> Self {
        let mut range_locks = RangeLocks::default();
        if uses_log {
            range_locks.hold(path);
        }
        Self {
            path: path.to_owned(),
            file: FileId::of(path),
            number: file_number(path).or(number),
            side_files: SideFiles::of(path),
            range_locks,
            uses_log,
            is_replaced: false,
            is_log_lost: false,
            damage: None,
            rescued: None,
        }
    }

    pub(super) fn number(&self) -> Option<u32> {
        self.number
    }

    /// The damage that this store found, if the file is still the one that has it.
    pub(super) fn damage_of_this_file(&self) -> Option<String> {
        let is_other = self.is_replaced || self.has_other_file();
        self.damage.clone().filter(|_| !is_other)
    }

    /// Whether a write is safe. The log gets a line only for the first problem.
    pub(super) fn check(&mut self, conn: Option<&Connection>) -> Result<(), StoreError> {
        if let Some(cause) = &self.damage {
            return Err(StoreError::Damaged(cause.clone()));
        }
        if let Some(reason) = known_damage(&self.path) {
            return Err(self.stop_for_damage(
                conn,
                format!(
                    "database disk image is malformed (reported earlier in this process: {reason})"
                ),
            ));
        }
        self.check_file(conn)
    }

    /// Whether the store still has the file that it opened, and its log.
    pub(super) fn check_file(&mut self, conn: Option<&Connection>) -> Result<(), StoreError> {
        if self.is_replaced {
            return Err(StoreError::Replaced);
        }
        if self.is_log_lost {
            return Err(StoreError::LogLost);
        }
        if self.has_other_file() {
            self.is_replaced = true;
            self.stop_last_checkpoint(conn);
            error!(target: LOG, "{REPLACED}");
            return Err(StoreError::Replaced);
        }
        if self.has_lost_log() {
            self.is_log_lost = true;
            self.stop_last_checkpoint(conn);
            if let Err(reason) = self.rescue(Moment::Write) {
                error!(
                    target: LOG,
                    "Could not capture the retired WAL generation of {} at halt: {reason}. close() retries the capture \
                     and refuses to settle without it.",
                    show_path(&self.path),
                );
            }
            error!(target: LOG, "{LOG_LOST_LOG}");
            return Err(StoreError::LogLost);
        }
        Ok(())
    }

    fn has_other_file(&self) -> bool {
        if self.file.is_some() && FileId::of(&self.path) != self.file {
            return true;
        }
        // A header without a number means that the number is still in the log.
        let now = self.number.and_then(|_| file_number(&self.path));
        now.is_some() && now != self.number
    }

    fn has_lost_log(&mut self) -> bool {
        if !self.side_files.is_empty() {
            return !self.side_files.are_still_at(&self.path);
        }
        if !self.uses_log {
            return false;
        }
        // The files were not there when the store looked for them the first time.
        if holds_deleted_log(&self.path) {
            return true;
        }
        self.side_files = SideFiles::of(&self.path);
        false
    }

    /// Ends all writes after an error that says that the file is damaged.
    pub(super) fn stop_for_damage(
        &mut self,
        conn: Option<&Connection>,
        cause: String,
    ) -> StoreError {
        mark_damaged(&self.path, &cause);
        self.stop_last_checkpoint(conn);
        let path = show_path(&self.path);
        error!(
            target: LOG,
            "state.db {path} reported structural corruption outside the FTS indexes ({cause}); quarantining this \
             handle: no further writes, no automatic reopen, no explicit WAL checkpoint at close. Stop the gateway and \
             run `hermes sessions recover --source {path} --inspect-only`.",
        );
        self.damage = Some(cause.clone());
        StoreError::Damaged(cause)
    }

    /// The last connection to a file copies the log into it when it closes. After a problem, this would damage the file.
    fn stop_last_checkpoint(&self, conn: Option<&Connection>) {
        if let Some(conn) = conn
            && let Err(error) = conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        {
            error!(
                target: LOG,
                "Could not disable SQLite's close-time checkpoint on the quarantined handle for {}; closing it may \
                 checkpoint retired frames over the newer generation.\n{}",
                show_path(&self.path),
                sqlite_message(&error),
            );
        }
    }

    /// Saves the lost log one time, and returns its new place.
    fn rescue(&mut self, moment: Moment) -> Result<PathBuf, String> {
        if let Some(folder) = &self.rescued {
            return Ok(folder.clone());
        }
        let folder = rescue::save(&self.path, self.side_files, moment)?;
        warn!(
            target: LOG,
            "Captured the retired WAL generation of {} at {} to {}; read its manifest.json before deciding whether those \
             frames belong on top of the file now at the path.",
            show_path(&self.path),
            moment.name(),
            show_path(&folder),
        );
        self.rescued = Some(folder.clone());
        Ok(folder)
    }

    /// Why nobody may copy the log into the file or repair the file now.
    pub(super) fn problem(&self) -> Option<String> {
        if let Some(cause) = &self.damage {
            Some(format!("structural corruption ({cause})"))
        } else if self.is_replaced {
            Some("a replaced state.db file".to_owned())
        } else if self.is_log_lost {
            Some("a deleted WAL generation (split-brain)".to_owned())
        } else {
            None
        }
    }

    /// Locks shared memory that `SQLite` made after the open.
    pub(super) fn renew_locks(&mut self) {
        if !self.range_locks.is_empty() {
            self.range_locks.hold(&self.path);
        }
    }

    /// Prepares the close, and says if the log can go into the file. A lost log must be safe first: it goes away with the
    /// connection.
    pub(super) fn settle(&mut self, conn: &Connection) -> Result<bool, StoreError> {
        let path = self.path.clone();
        let path = show_path(&path);
        let is_lost = self.is_log_lost || (!self.side_files.is_empty() && self.has_lost_log());
        if is_lost {
            self.is_log_lost = true;
            self.stop_last_checkpoint(Some(conn));
            let folder = self.rescue(Moment::Close).map_err(|reason| {
                error!(
                    target: LOG,
                    "Could not capture the retired WAL generation of {path} at close: {reason}. The handle stays open \
                     and close() retries the capture; those frames are NOT yet preserved.",
                );
                StoreError::LogNotSaved(reason)
            })?;
            warn!(
                target: LOG,
                "Skipping the close-time WAL checkpoint for {path}: this handle's WAL/SHM generation was deleted or \
                 replaced; the retired generation is captured at {}. Stop the other writers before reopening and inspect \
                 the capture before deciding its disposition.",
                show_path(&folder),
            );
            return Ok(false);
        }
        let problem = self.problem().or_else(|| {
            log_header::damage(&self.path).inspect(|_| self.stop_last_checkpoint(Some(conn)))
        });
        if let Some(problem) = &problem {
            warn!(
                target: LOG,
                "Skipping the close-time WAL checkpoint for {path}: this handle observed {problem}. Take a snapshot of \
                 state.db, -wal and -shm before restarting, then run `hermes sessions recover --source {path} \
                 --inspect-only`.",
            );
        }
        Ok(problem.is_none())
    }

    pub(super) fn release_locks(&mut self) {
        self.range_locks.release();
    }

    /// The last connection deletes the log when it closes. So its files are not lost, and new ones are fine.
    pub(super) fn forget_log(&mut self) {
        self.side_files = SideFiles::default();
    }

    /// Goes on with a new connection to the same file.
    pub(super) fn go_on(&mut self, uses_log: bool) {
        self.uses_log = uses_log;
        if uses_log {
            self.range_locks.hold(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::{
        files::{LOG as LOG_FILE, SHARED_MEMORY, beside, live::LiveConnection},
        testing::is_alone,
    };

    use super::*;

    /// A guard that saw no files of the log, and a connection that made them after that.
    fn guard_before_log(path: &Path) -> (Guard, LiveConnection) {
        let conn = LiveConnection::open(path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL").unwrap();
        drop(conn);
        let guard = Guard::new(path, None, true);
        assert!(guard.side_files.is_empty());
        let conn = LiveConnection::open(path).unwrap();
        conn.execute_batch("CREATE TABLE a (b)").unwrap();
        (guard, conn)
    }

    fn delete_log(path: &Path) {
        for suffix in [LOG_FILE, SHARED_MEMORY] {
            fs::remove_file(beside(path, suffix)).unwrap();
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_store_reopens_after_saving_a_deleted_log() {
        if !is_alone("store::guard::tests::a_store_reopens_after_saving_a_deleted_log") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || crate::Store::open_alone(&path, crate::StoreOptions::default()).unwrap();
        let store = open();
        delete_log(&path);
        store.close().unwrap();
        open().close().unwrap();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn shared_memory_that_came_after_the_open_gets_a_lock_too() {
        use nix::libc;
        use std::{io, os::fd::AsRawFd};

        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let conn = LiveConnection::open(&path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE a (b)")
            .unwrap();
        drop(conn);
        // SQLite makes the shared memory at the first read.
        let conn = LiveConnection::open(&path).unwrap();
        let mut guard = Guard::new(&path, None, true);
        conn.query_row("SELECT COUNT(*) FROM a", [], |_| Ok(()))
            .unwrap();
        guard.renew_locks();
        let memory = beside(&path, SHARED_MEMORY);
        let try_write_lock = || -> io::Result<()> {
            drop(fs::File::open(&memory).unwrap());
            let file = fs::OpenOptions::new().write(true).open(&memory).unwrap();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the system has these small numbers in short fields"
            )]
            let byte = libc::flock {
                l_type: libc::F_WRLCK as libc::c_short,
                l_whence: libc::SEEK_SET as libc::c_short,
                l_start: 128,
                l_len: 1,
                l_pid: 0,
            };
            #[cfg(target_os = "macos")]
            ferrmes_open_file_lock::set_lock(file.as_raw_fd(), &byte)?;
            #[cfg(target_os = "linux")]
            nix::fcntl::fcntl(file.as_raw_fd(), nix::fcntl::FcntlArg::F_OFD_SETLK(&byte))?;
            Ok(())
        };
        let refused = try_write_lock().map_err(|error| error.kind());
        assert_eq!(refused, Err(io::ErrorKind::WouldBlock));
        guard.release_locks();
        try_write_lock().unwrap();
    }

    #[test]
    fn a_log_that_came_after_the_open_is_watched_too() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let (mut guard, conn) = guard_before_log(&path);
        guard.check(Some(&conn)).unwrap();
        delete_log(&path);
        assert!(matches!(guard.check(Some(&conn)), Err(StoreError::LogLost)));
        guard.release_locks();
    }

    /// Hermes looks at its own open files only on Linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_log_that_somebody_deleted_before_the_first_look_is_lost() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let (mut guard, conn) = guard_before_log(&path);
        delete_log(&path);
        assert!(matches!(guard.check(Some(&conn)), Err(StoreError::LogLost)));
        guard.release_locks();
    }
}
