//! File-level administration of `state.db`, without opening a store or changing its schema.
//! Behavior and diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod copy;
mod quick;
mod restore;
mod verify;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::Connection;

use crate::{
    StoreError,
    files::{beside, folder_of, live::LiveConnection},
    store::test_run,
};

pub use quick::{QuickSnapshot, quick_snapshot};

use self::{
    copy::{BACKUP_LOG, safe_copy},
    restore::{epoch_floor, has_table, restore},
    verify::{pragma_check, verify},
};

/// Above this limit the normal integrity check uses a header and schema probe instead of walking all pages.
pub const DEFAULT_MAX_BYTES: u64 = 2 << 30;
/// How long the online copy waits while `SQLite` reports no progress.
pub const WAIT: Duration = Duration::from_secs(10);

const PREFIX: &str = "state.db.pre-update-emergency-";
const ABANDONED: Duration = Duration::from_hours(2);
const KEEP: usize = 2;

/// Report on an archived database; an unavailable check must not be treated as a good copy.
#[derive(Debug)]
pub struct Verification {
    /// `None` means the file could not be checked; `Some(false)` means the check rejected it.
    pub valid: Option<bool>,
    pub message: String,
    pub size: Option<u64>,
}

/// A successful emergency preflight, or the absence of a database to copy.
#[derive(Debug)]
pub enum EmergencyBackup {
    Missing(&'static str),
    Saved { path: PathBuf, bytes: u64 },
}

/// A handle to one database file. Operations block; async callers should use a blocking worker.
pub struct BackupAdmin<'a> {
    path: &'a Path,
    writable: bool,
}

impl<'a> BackupAdmin<'a> {
    #[must_use]
    pub fn new(path: &'a Path, writable: bool) -> Self {
        Self { path, writable }
    }

    /// Copy all committed pages, including pages in the WAL. `false` means the archive caller must mark the file
    /// as not captured. The output path is an archive or staging file, never a live database.
    #[must_use]
    pub fn backup_to(&self, dst: &Path, wait: Duration) -> bool {
        safe_copy(self.path, dst, wait)
    }

    /// Write a checked emergency copy beside the source and keep the latest two published copies.
    ///
    /// # Errors
    /// Returns an error if a copy cannot be made, checked, or published. Earlier copies are retained on failure.
    pub fn preflight_backup(&self) -> Result<EmergencyBackup, StoreError> {
        self.preflight_with_limit(DEFAULT_MAX_BYTES)
    }

    fn preflight_with_limit(&self, max_bytes: u64) -> Result<EmergencyBackup, StoreError> {
        let source = self.path;
        test_run::check(source)?;
        if !source.exists() {
            return Ok(EmergencyBackup::Missing(
                "state.db not found (fresh install?)",
            ));
        }
        let home = folder_of(source);
        reclaim_abandoned(home);
        let stamp = chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S-%6fZ");
        let name = format!("{PREFIX}{stamp}-{}", std::process::id());
        let staging = Staging(home.join(format!("{name}.partial")));
        let destination = home.join(format!("{name}.bak"));
        if !self.backup_to(&staging.0, WAIT) {
            return Err(StoreError::Backup(
                "SQLite safe copy failed; previous emergency snapshots were retained".into(),
            ));
        }
        let bytes = fs::metadata(&staging.0)
            .map_err(|source| at_file(&staging.0, source))?
            .len();
        let bad_copy = |reason| {
            StoreError::Backup(format!("SQLite snapshot integrity check failed: {reason}"))
        };
        if bytes > max_bytes {
            let result = verify(&staging.0, max_bytes, false);
            if result.valid != Some(true) {
                return Err(bad_copy(result.message));
            }
        } else {
            let conn = LiveConnection::open(&staging.0)?;
            let result = pragma_check(&conn, "PRAGMA quick_check")?;
            if result != ["ok"] {
                let rows: Vec<_> = result
                    .iter()
                    .map(|s| {
                        format!(
                            "({},)",
                            crate::hermes_format::repr::cell_repr(rusqlite::types::ValueRef::Text(
                                s.as_bytes()
                            ))
                        )
                    })
                    .collect();
                return Err(bad_copy(format!("[{}]", rows.join(", "))));
            }
        }
        fs::rename(&staging.0, &destination).map_err(|source| at_file(&destination, source))?;
        fs::File::open(home).and_then(|dir| dir.sync_all()).ok();
        prune(home);
        Ok(EmergencyBackup::Saved {
            path: destination,
            bytes,
        })
    }

    /// Check an archived copy. A cap of zero walks all pages, regardless of size.
    #[must_use]
    pub fn verify_file(path: &Path, max_bytes: u64) -> Verification {
        verify(path, max_bytes, true)
    }

    /// Restores a checked snapshot under the gateway's maintenance lock. Returns `false` if the source fails verification,
    /// the destination's epoch is unreadable, another gateway owns the profile, or publication is refused.
    /// The callback, when supplied, runs before publication with other `SQLite` writers held off on the page-copy route.
    ///
    /// If the page copy fails after calling `before_publish`, the fallback can call it again.
    ///
    /// # Errors
    /// Returns an error if the handle is read-only or the test guard rejects either path.
    pub fn restore_from(
        &self,
        src: &Path,
        before_publish: Option<&mut dyn FnMut() -> io::Result<()>>,
    ) -> Result<bool, StoreError> {
        if !self.writable {
            return Err(StoreError::ReadOnlyRestore(self.path.to_owned()));
        }
        test_run::check(src)?;
        test_run::check(self.path)?;
        Ok(restore(src, self.path, before_publish))
    }

    /// Read the last runtime epoch. An absent file, table or row has epoch zero.
    ///
    /// # Errors
    /// Returns an error if the epoch cannot be read, rather than guessing a value.
    pub fn restore_epoch_floor(&self) -> Result<i64, StoreError> {
        test_run::check(self.path)?;
        epoch_floor(self.path)
    }

    /// Counts sessions and messages without migrating or modifying the file. `None` means unknown, not zero.
    #[must_use]
    pub fn session_row_counts(&self) -> Option<(i64, i64)> {
        test_run::check(self.path).ok()?;
        if !self.path.is_file() {
            return None;
        }
        let conn = LiveConnection::read_only(self.path).ok()?;
        Some((
            count(&conn, "SELECT COUNT(*) FROM sessions").ok()?,
            count(&conn, "SELECT COUNT(*) FROM messages").ok()?,
        ))
    }

    /// Probe an archived copy for the table used by the downgrade guard.
    ///
    /// # Errors
    /// Returns an error if the archive cannot be read.
    pub fn has_runtime_ledger_table(path: &Path) -> Result<bool, StoreError> {
        test_run::check(path)?;
        let conn = LiveConnection::read_only(path)?;
        Ok(has_table(&conn, "session_admissions")?)
    }

    /// Whether either runtime ledger contains rows. Missing or unreadable ledgers return `false`.
    #[must_use]
    pub fn has_runtime_ledger_rows(path: &Path) -> bool {
        test_run::check(path).is_ok() && path.is_file() && LiveConnection::read_only(path).is_ok_and(|conn| {
            conn.query_row("SELECT EXISTS(SELECT 1 FROM session_admissions) OR EXISTS(SELECT 1 FROM worker_executions)", [], |row| row.get(0)).unwrap_or(false)
        })
    }
}

fn count(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |row| row.get(0))
}

fn at_file(path: &Path, source: io::Error) -> StoreError {
    StoreError::File {
        path: path.to_owned(),
        source,
    }
}

struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            fs::remove_file(beside(&self.0, suffix)).ok();
        }
    }
}

fn entries(home: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(home)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .as_encoded_bytes()
                .starts_with(PREFIX.as_bytes())
        })
}

fn reclaim_abandoned(home: &Path) {
    for entry in entries(home) {
        if entry.file_name().to_string_lossy().contains(".partial")
            && fs::metadata(entry.path())
                .and_then(|info| info.modified())
                .is_ok_and(|modified| {
                    SystemTime::now()
                        .duration_since(modified)
                        .is_ok_and(|age| age > ABANDONED)
                })
        {
            fs::remove_file(entry.path()).ok();
        }
    }
}

fn prune(home: &Path) {
    let mut copies: Vec<_> = entries(home)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bak"))
        .collect();
    copies.sort_unstable_by(|a, b| b.cmp(a));
    for old in copies.into_iter().skip(KEEP) {
        if let Err(error) = fs::remove_file(&old) {
            tracing::warn!(target: BACKUP_LOG, "Could not prune emergency snapshot {}: {error}", crate::hermes_format::show_path(&old));
        }
    }
}

#[cfg(test)]
mod tests {
    //! Backup and restore cases that need a tracked connection or a small size cap.

    use rusqlite::Connection;
    use serde_json::{Value, json};

    use super::*;

    fn answers() -> Value {
        serde_json::from_str(include_str!("../../tests/hermes/backup_answers.json")).unwrap()
    }

    #[derive(Clone, Default)]
    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn observed<T>(home: &Path, observe: impl FnOnce() -> T) -> (T, Value) {
        let log = Capture::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(move || writer.clone())
            .finish();
        let result = tracing::subscriber::with_default(subscriber, observe);
        let home = home.canonicalize().unwrap();
        let contents = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let lines = contents
            .lines()
            .map(|line| {
                let line = line
                    .trim_start()
                    .replace(&*home.to_string_lossy(), "<home>");
                line.strip_prefix("WARN ")
                    .map_or_else(|| line.clone(), |rest| format!("WARNING {rest}"))
            })
            .filter(|line| line.contains("hermes_cli.backup_"))
            .collect::<Vec<_>>();
        (result, json!(lines))
    }

    #[test]
    fn backup_refusals_match_the_hermes_log() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let snapshot = home.join("snapshot.db");
        Connection::open(&snapshot)
            .unwrap()
            .execute_batch(
                "CREATE TABLE messages (body TEXT); INSERT INTO messages VALUES ('saved')",
            )
            .unwrap();
        let dest = home.join("state.db");
        let damaged = home.join("damaged");
        fs::create_dir(&damaged).unwrap();
        let bad_epoch = damaged.join("state.db");
        fs::write(&bad_epoch, b"not a database".repeat(64)).unwrap();
        let zero = home.join("zeroed.db");
        fs::write(&zero, [0; 4096]).unwrap();
        let answers = answers();
        let read_only = BackupAdmin::new(&dest, false)
            .restore_from(&snapshot, None)
            .unwrap_err();
        let unreadable = BackupAdmin::new(&bad_epoch, false)
            .restore_epoch_floor()
            .unwrap_err();
        let zeroed = BackupAdmin::new(&zero, false)
            .preflight_backup()
            .unwrap_err();
        assert_eq!(
            json!([
                read_only.name_in_python(),
                unreadable.name_in_python(),
                zeroed.name_in_python()
            ]),
            answers["error_classes"]
        );
        let logs = &answers["logs"];
        let lock = fs::File::create(home.join("gateway.lock")).unwrap();
        lock.try_lock().unwrap();
        for (name, source, target) in [
            ("reserved", &snapshot, &dest),
            ("bad_snapshot", &zero, &dest),
            ("bad_epoch", &snapshot, &bad_epoch),
        ] {
            let (restored, captured) = observed(&home, || {
                BackupAdmin::new(target, true)
                    .restore_from(source, None)
                    .unwrap()
            });
            assert!(!restored);
            assert_eq!(
                captured,
                crate::testing::apply_brand_json(logs[name].clone())
            );
        }
        let fixture = Connection::open(bad_epoch.with_file_name("seed.db")).unwrap();
        fixture
            .execute_batch(
                "CREATE TABLE messages(body); INSERT INTO messages SELECT hex(zeroblob(8192));",
            )
            .unwrap();
        drop(fixture);
        let contents = fs::read(bad_epoch.with_file_name("seed.db")).unwrap();
        fs::write(&bad_epoch, &contents[..4200]).unwrap();
        let (copied, captured) = observed(&home, || {
            BackupAdmin::new(&bad_epoch, false).backup_to(&home.join("copy.db"), WAIT)
        });
        assert!(!copied);
        assert_eq!(captured, logs["failed_copy"]);
    }

    #[test]
    fn restore_fallback_refuses_an_in_process_handle() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let snapshot = home.join("snapshot.db");
        Connection::open(&snapshot)
            .unwrap()
            .execute_batch("CREATE TABLE messages (body TEXT)")
            .unwrap();
        let damaged = home.join("damaged");
        fs::create_dir(&damaged).unwrap();
        let dst = damaged.join("open-here.db");
        let original = b"not a database".repeat(64);
        fs::write(&dst, &original).unwrap();
        let held = LiveConnection::read_only(&dst).unwrap();
        let (restored, logged) = observed(&home, || {
            BackupAdmin::new(&dst, true)
                .restore_from(&snapshot, None)
                .unwrap()
        });
        let answers = answers();
        assert_eq!(
            json!([restored, fs::read(&dst).unwrap() == original]),
            answers["local_holder"]
        );
        assert_eq!(logged, answers["logs"]["local_holder"]);
        drop(held);
    }

    #[test]
    fn preflight_changes_check_at_the_hermes_size_cap() {
        let oracle = answers();
        let expected = &oracle["preflight_cap"];
        assert_eq!(json!(DEFAULT_MAX_BYTES), expected["default"]);
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE runtime_epoch (epoch INTEGER CHECK (epoch > 0));
            PRAGMA ignore_check_constraints=ON;
            INSERT INTO runtime_epoch VALUES (0);",
            )
            .unwrap();
        let bytes = path.metadata().unwrap().len();
        let admin = BackupAdmin::new(&path, false);
        assert_eq!(
            json!(admin.preflight_with_limit(bytes).unwrap_err().to_string()),
            expected["at_cap"]
        );
        let above = admin.preflight_with_limit(bytes - 1).unwrap();
        assert_eq!(
            json!(matches!(above, EmergencyBackup::Saved {path, ..} if path.is_file())),
            expected["above_cap"]
        );
    }
}
