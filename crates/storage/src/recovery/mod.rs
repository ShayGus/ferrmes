//! Saves the chats of a damaged database into a new file.
//!
//! `SQLite` never opens the damaged file itself, but a private copy of it. The new file gets the chats, and makes its
//! search indexes for itself. Nothing puts the new file in the place of the old one. The rules and the texts are those of
//! `persistence/sqlite/admin/_recovery.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

mod cleanup;
mod cursor;
mod pages;
mod paths;
mod salvage;
mod tables;
mod verify;

use std::{
    fs::OpenOptions,
    io::{self, Write as _},
    ops::ControlFlow,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use crate::{
    Store, StoreError, StoreOptions,
    error::sqlite_message,
    files::{folder_of, live::LiveConnection},
    hermes_format::{os_error, python_json_in_lines},
    maintenance::Maintenance,
};

pub use paths::with_user_home;
use paths::{Fingerprint, Paths, Snapshot, check_space, facts, refused};
use tables::{Inspection, Status, TableCopy};
use verify::Verification;

/// Why there is no new file, or why nobody can use it.
#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    /// A path is wrong, or another program works with the files.
    #[error("{0}")]
    Refused(String),
    /// The damaged file does not have what the work needs.
    #[error("{0}")]
    Source(String),
    #[error("{}", os_error(source, &[path]))]
    File { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{}", sqlite_message(.0))]
    Sqlite(#[from] rusqlite::Error),
    /// The caller wanted the end.
    #[error("the recovery was stopped")]
    Stopped,
}

/// How many rows of one table are in the new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyProgress {
    pub table: &'static str,
    pub copied: u64,
    /// `None` if nobody can count them.
    pub total: Option<i64>,
}

/// What to save, and where.
#[derive(Clone, Copy, Debug)]
pub struct Recovery<'a> {
    pub source: &'a Path,
    /// This file must not exist.
    pub output: &'a Path,
    /// The folder for the private copy. Without one, it is the folder of the output.
    pub work_folder: Option<&'a Path>,
    /// How many rows go into the new file at a time.
    pub chunk_size: i64,
    /// Whether to save a part of the rows if nobody can read all.
    pub allow_partial: bool,
}

/// What a recovery or a look at a file found.
#[derive(Clone, Debug)]
pub struct RecoveryReport(Value);

/// Who sees the work, and can end it.
struct Watch<'a> {
    chunk: usize,
    show: &'a dyn Fn(Option<CopyProgress>) -> ControlFlow<()>,
}

impl Watch<'_> {
    fn show(&self, progress: Option<CopyProgress>) -> Result<(), RecoveryError> {
        match (self.show)(progress) {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(()) => Err(RecoveryError::Stopped),
        }
    }
}

impl RecoveryReport {
    /// Whether all chats can be read.
    #[must_use]
    pub fn is_recoverable(&self) -> bool {
        self.0["recoverable"] == true
    }

    /// Whether the new file has everything.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.0["complete"] == true
    }

    /// Whether the new file works.
    #[must_use]
    pub fn is_verified(&self) -> bool {
        self.0["verified"] == true
    }

    /// Whether the rows come from the pages, because nobody can read the list of the tables.
    #[must_use]
    pub fn is_best_effort(&self) -> bool {
        self.0["best_effort"] == true
    }

    /// The number of rows of one table in the new file.
    #[must_use]
    pub fn count(&self, table: &str) -> u64 {
        self.0["verification"]["table_counts"][table]
            .as_u64()
            .unwrap_or_default()
    }

    /// The report as Hermes shows it.
    #[must_use]
    pub fn to_json(&self) -> String {
        python_json_in_lines(self.0.clone())
    }

    /// Writes the report into a new file, and gives its path.
    ///
    /// # Errors
    ///
    /// If the file exists, or nobody can write it.
    pub fn save(&self, path: &Path) -> Result<PathBuf, RecoveryError> {
        let path = paths::new_file(path)?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| writeln!(file, "{}", self.to_json()))
            .map_err(|source| RecoveryError::File {
                path: path.clone(),
                source,
            })?;
        Ok(path)
    }
}

/// Looks which tables of a damaged file can be read. Without a `work_folder`, the private copy is beside the file.
/// `must_go_on` can end the work, and the private copy goes away then too.
///
/// # Errors
///
/// If nobody can copy the file or open the copy, or if the settings name another program for the chats.
pub fn inspect_for_recovery(
    source: &Path,
    work_folder: Option<&Path>,
    options: &StoreOptions,
    must_go_on: &dyn Fn() -> ControlFlow<()>,
) -> Result<RecoveryReport, RecoveryError> {
    options.check_provider(source)?;
    let watch = Watch {
        chunk: 1,
        show: &|_| must_go_on(),
    };
    let paths = Paths::check(source, None, work_folder)?;
    let before = Fingerprint::of(&paths.source)?;
    let space = check_space(&paths, &before)?;
    let (snapshot, found) = inspect(Snapshot::take(&paths, &before, &watch)?, &watch)?;
    let mut report = found.report();
    report.extend(facts(&json!({
        "operation": "inspect",
        "source": paths::text(&paths.source),
        "disk_space": space,
        "recoverable": found.errors.is_empty(),
        "source_bundle": snapshot.files,
        "source_fingerprint": before,
        "source_unchanged": Fingerprint::of(&paths.source)? == before,
    })));
    Ok(RecoveryReport(report.into()))
}

/// Saves the chats of a damaged file into a new one. `show` gets the progress, and `None` at other moments. It can end the
/// work, and a file that is not complete stays then.
///
/// # Errors
///
/// If a path is wrong, the damaged file does not have what the work needs, the new file does not take the rows, or the
/// settings name another program for the chats.
pub fn recover(
    recovery: &Recovery<'_>,
    options: &StoreOptions,
    show: &dyn Fn(Option<CopyProgress>) -> ControlFlow<()>,
) -> Result<RecoveryReport, RecoveryError> {
    options.check_provider(recovery.source)?;
    let output = Paths::check(recovery.source, Some(recovery.output), recovery.work_folder)?.output;
    // Only this name can be the store of a profile, and then no program may use the profile during the work.
    let _reserved = output
        .filter(|output| output.file_name().is_some_and(|name| name == "state.db"))
        .map(|output| Maintenance::reserve(&[folder_of(&output)]))
        .transpose()?;
    let chunk = usize::try_from(recovery.chunk_size)
        .ok()
        .filter(|chunk| *chunk > 0)
        .ok_or_else(|| refused("chunk_size must be greater than zero"))?;
    let work = Work::prepare(recovery, options, Watch { chunk, show })?;
    if !work.found.errors.is_empty() && !recovery.allow_partial {
        return Err(RecoveryError::Source(format!(
            "Required canonical tables are not readable: {}. Re-run with --allow-partial to salvage every readable row \
             into a new database (the source is never modified).",
            work.found.errors.join("; ")
        )));
    }
    let missing: Vec<_> = ["sessions", "messages"]
        .into_iter()
        .filter(|table| !work.found.is_available(table))
        .collect();
    if missing.is_empty() {
        work.copy_tables(recovery.allow_partial)
    } else {
        pages::recover(&work, &missing)
    }
}

/// The parts of a recovery that is on its way.
struct Work<'a> {
    source: PathBuf,
    output: PathBuf,
    options: &'a StoreOptions,
    watch: Watch<'a>,
    before: Fingerprint,
    space: Value,
    snapshot: Snapshot,
    found: Inspection,
}

impl<'a> Work<'a> {
    fn prepare(
        recovery: &Recovery<'_>,
        options: &'a StoreOptions,
        watch: Watch<'a>,
    ) -> Result<Self, RecoveryError> {
        // Another program can have made the file before the work reserved the folder.
        let paths = Paths::check(recovery.source, Some(recovery.output), recovery.work_folder)?;
        let before = Fingerprint::of(&paths.source)?;
        let space = check_space(&paths, &before)?;
        let (snapshot, found) = inspect(Snapshot::take(&paths, &before, &watch)?, &watch)?;
        Ok(Self {
            source: paths.source,
            output: paths.output.unwrap_or_default(),
            options,
            watch,
            before,
            space,
            snapshot,
            found,
        })
    }

    /// The new file with all tables. Rows can come before the rows that they need.
    fn make_output(&self) -> Result<LiveConnection, RecoveryError> {
        drop(Store::open(&self.output, self.options.clone())?);
        let conn = LiveConnection::open(&self.output)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", false)?;
        Ok(conn)
    }

    fn copy_tables(&self, is_salvage: bool) -> Result<RecoveryReport, RecoveryError> {
        let from = open_copy(&self.snapshot.path)?;
        from.execute_batch("PRAGMA writable_schema=ON")?;
        let to = self.make_output()?;
        if tables::TOPICS
            .iter()
            .any(|table| self.found.is_available(table))
        {
            tables::make_topics(&to)?;
        }
        let mut copies = Vec::new();
        for table in tables::copied() {
            copies.push((table, self.copy_table(&from, &to, table, is_salvage)?));
        }
        let cleaned = is_salvage
            .then(|| cleanup::remove_orphans(&to))
            .transpose()?;
        let derived = cleanup::finish(&to)?;
        drop((from, to));
        self.watch.show(None)?;

        let expected: Vec<_> = tables::CANONICAL
            .into_iter()
            .chain([tables::DELIVERIES])
            .filter_map(|table| Some((table, self.found.rows(table)?)))
            .collect();
        let mut verification = Verification::of(
            &self.output,
            &verify::Expected {
                counts: &expected,
                copies: &copies,
                is_partial: is_salvage,
                cleaned: cleaned.as_ref(),
            },
        )?;
        if !self.is_source_unchanged()? {
            verification.source_changed();
            verification.is_complete = false;
        }
        self.report(
            &verification,
            &json!({
                "allow_partial": is_salvage,
                "copy": report_of(&copies),
                "orphan_cleanup": cleaned.map(|cleaned| cleaned.report),
                "derived_metadata": derived,
            }),
        )
    }

    fn copy_table(
        &self,
        from: &Connection,
        to: &Connection,
        table: &'static str,
        is_salvage: bool,
    ) -> Result<TableCopy, RecoveryError> {
        if !tables::CANONICAL.contains(&table) && !self.found.is_available(table) {
            return Ok(TableCopy::without_rows(Status::Missing, None, &json!({})));
        }
        if table == tables::DELIVERIES {
            tables::make_deliveries(to)?;
        }
        let rows = self.found.rows(table);
        if table == tables::META
            && let Some(problem) = tables::meta_problem(from, to, rows, is_salvage)?
        {
            return Ok(problem);
        }
        if is_salvage {
            salvage::copy(from, to, table, rows, &self.watch)
        } else if table == tables::META {
            tables::copy_meta(from, to, rows, &self.watch)
        } else {
            tables::copy(from, to, table, rows, &self.watch)
        }
    }

    fn is_source_unchanged(&self) -> Result<bool, RecoveryError> {
        Ok(Fingerprint::of(&self.source)? == self.before)
    }

    fn report(
        &self,
        verification: &Verification,
        more: &Value,
    ) -> Result<RecoveryReport, RecoveryError> {
        let is_unchanged = self.is_source_unchanged()?;
        let mut report = facts(&json!({
            "operation": "recover",
            "source": paths::text(&self.source),
            "output": paths::text(&self.output),
            "source_bundle": self.snapshot.files,
            "source_fingerprint": self.before,
            "source_unchanged": is_unchanged,
            "disk_space": self.space,
            "inspection": self.found.report(),
            "verification": verification.report(),
            "complete": verification.is_complete && is_unchanged,
            "partial": verification.has_loss,
            "verified": verification.is_healthy && is_unchanged,
            "installed": false,
            "runtime_state": {
                "policy": "transcript-only; runtime ledger excluded; fresh epoch on activation",
                "excluded_tables": self.found.runtime_tables(),
            },
        }));
        report.extend(facts(more));
        Ok(RecoveryReport(report.into()))
    }
}

const BUSY_TIMEOUT: Duration = Duration::from_secs(1);

fn open_copy(path: &Path) -> rusqlite::Result<LiveConnection> {
    let conn = LiveConnection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(conn)
}

fn inspect(snapshot: Snapshot, watch: &Watch<'_>) -> Result<(Snapshot, Inspection), RecoveryError> {
    let found = Inspection::of(&*open_copy(&snapshot.path)?, watch)?;
    Ok((snapshot, found))
}

fn report_of(copies: &[(&'static str, TableCopy)]) -> Map<String, Value> {
    copies
        .iter()
        .map(|(table, copy)| ((*table).to_owned(), copy.report()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs};

    use super::*;

    fn source(folder: &Path) -> PathBuf {
        let path = folder.join("damaged.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, source TEXT, started_at REAL);
             CREATE TABLE messages (id INTEGER PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, timestamp REAL);
             INSERT INTO sessions VALUES ('20260810_101112_ab12cd', 'cli', 1786300000.5);
             INSERT INTO messages VALUES (1, '20260810_101112_ab12cd', 'user', 'Hello', 1786300001.5);",
        )
        .unwrap();
        path
    }

    fn save(
        source: &Path,
        show: &dyn Fn(Option<CopyProgress>) -> ControlFlow<()>,
    ) -> Result<RecoveryReport, RecoveryError> {
        let output = source.with_file_name("recovered.db");
        let recovery = Recovery {
            source,
            output: &output,
            work_folder: None,
            chunk_size: 1000,
            allow_partial: false,
        };
        recover(&recovery, &StoreOptions::default(), show)
    }

    /// `test_fingerprint_error_enumerates_parent_cli_session` of Hermes.
    #[test]
    fn a_change_during_the_copy_names_the_programs_to_stop() {
        let folder = tempfile::tempdir().unwrap();
        let source = source(folder.path());
        let paths = Paths::check(&source, None, None).unwrap();
        let before = Fingerprint::of(&source).unwrap();
        fs::write(folder.path().join("damaged.db-journal"), "new").unwrap();
        let watch = Watch {
            chunk: 1,
            show: &|_| ControlFlow::Continue(()),
        };
        let error = Snapshot::take(&paths, &before, &watch)
            .unwrap_err()
            .to_string();
        for words in [
            "Stop every ferrmes process",
            "CLI session",
            "fresh shell",
            "snapshot",
        ] {
            assert!(error.contains(words), "{error}");
        }
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    /// `_verify_recovered_database` of Hermes: a source that changed later makes the new file one that nobody may use.
    #[test]
    fn a_change_during_the_work_fails_the_check() {
        let folder = tempfile::tempdir().unwrap();
        let source = source(folder.path());
        let report = save(&source, &|progress| {
            if progress.is_some() {
                fs::write(folder.path().join("damaged.db-journal"), "new").unwrap();
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        assert!(!report.is_verified());
        assert!(!report.is_complete());
        assert_eq!(report.count("messages"), 1);
        assert_eq!(report.0["source_unchanged"], false);
        assert_eq!(
            report.0["verification"]["errors"],
            json!(["the source database bundle changed during recovery"])
        );
    }

    /// `_copy_source_bundle` of Hermes: closing a copied file would drop the locks of an open connection.
    #[test]
    fn a_file_that_this_program_has_open_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let source = source(folder.path());
        let _open = LiveConnection::open(&source).unwrap();
        let go_on = || ControlFlow::Continue(());
        let error = inspect_for_recovery(&source, None, &StoreOptions::default(), &go_on)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("a connection to it is still open in this process"),
            "{error}"
        );
    }

    /// `KeyboardInterrupt` in the progress callback of Hermes ends the work, and the private copy goes away.
    #[test]
    fn the_caller_can_end_the_work() {
        let folder = tempfile::tempdir().unwrap();
        let source = source(folder.path());
        let result = save(&source, &|progress| {
            if progress.is_some_and(|now| now.table == "messages" && now.copied == 1) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert!(matches!(result, Err(RecoveryError::Stopped)));
        let mut names: Vec<_> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.starts_with("recovered.db"))
            .collect();
        names.sort();
        // The store keeps the columns of its tables in `cache`.
        assert_eq!(names, ["cache", "damaged.db"]);
    }

    /// `inspect_session_database` of Hermes: `KeyboardInterrupt` ends a look at each moment, and the private copy goes away.
    #[test]
    fn the_caller_can_end_a_look() {
        let folder = tempfile::tempdir().unwrap();
        let source = source(folder.path());
        fs::write(folder.path().join("damaged.db-journal"), "old").unwrap();
        let look = |last: usize| {
            let asked = Cell::new(0);
            let go_on = || {
                asked.set(asked.get() + 1);
                if asked.get() < last {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            };
            let result = inspect_for_recovery(&source, None, &StoreOptions::default(), &go_on);
            (result, asked.get())
        };
        let (all, moments) = look(usize::MAX);
        assert!(all.unwrap().is_recoverable());
        // Before and after the copy of each of the two files, and after each of the 15 tables of `_INVENTORY_TABLES`.
        assert_eq!(moments, 2 * 2 + 15);
        for last in 1..=moments {
            let (result, asked) = look(last);
            assert!(matches!(result, Err(RecoveryError::Stopped)), "{last}");
            assert_eq!(asked, last);
            let mut names: Vec<_> = fs::read_dir(folder.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            assert_eq!(names, ["damaged.db", "damaged.db-journal"]);
        }
    }
}
