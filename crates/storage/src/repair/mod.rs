//! Repairs a database whose list of tables is damaged.
//!
//! `SQLite` reads this list before the first statement, so each statement fails, also if all messages are fine. The repair
//! works on a copy, and only a copy that works goes back into the file. The rules and the texts are those of `repair.py`
//! of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

mod attempts;
mod backup;
mod copy;
mod health;
mod reconcile;
mod steps;
mod structure;

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};

use rusqlite::{Connection, ErrorCode, backup::Backup};
use tracing::{error, warn};

use crate::{
    StoreError, StoreOptions,
    error::{is_lock, sqlite_message},
    files::{
        beside,
        live::LiveConnection,
        lock_file::{FileLock, NoLock, try_as_owner},
    },
    hermes_format::{LOG, os_error, repr::str_repr, show_path},
    holders::foreign_holders,
    journal::{self, JournalMode},
};

#[cfg(test)]
pub(crate) use attempts::fingerprint;
#[cfg(test)]
pub(crate) use backup::{save as save_backup, space_problems};
pub(crate) use health::{Health, check};
pub(crate) use reconcile::{add_missing_parts, missing_part};
pub(crate) use structure::is_damaged as has_structural_damage;

/// The files that `SQLite` puts beside a database.
const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];
/// How long to wait for another program that repairs the file. In a large file it can need minutes.
const WAIT_FOR_REPAIR: Duration = Duration::from_mins(2);
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether this program did not try to repair the file before.
pub(crate) fn is_first_try(path: &Path) -> bool {
    static TRIED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
    TRIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_owned())
}

/// What a repair did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// How the file came to work. `None` if it does not.
    pub(crate) strategy: Option<&'static str>,
    pub(crate) backup: Option<PathBuf>,
    /// Why the file does not work.
    pub(crate) error: Option<String>,
}

/// Returns `true` if the file works now. The log says why it does not.
pub(crate) fn repair(path: &Path, options: &StoreOptions) -> bool {
    repair_for(WAIT_FOR_REPAIR, path, options, true)
        .strategy
        .is_some()
}

/// A repair that the person asked for.
pub(crate) fn repair_now(path: &Path, options: &StoreOptions, with_backup: bool) -> Report {
    repair_for(WAIT_FOR_REPAIR, path, options, with_backup)
}

pub(crate) fn repair_for(
    wait: Duration,
    path: &Path,
    options: &StoreOptions,
    with_backup: bool,
) -> Report {
    crate::startup_progress::report(Duration::from_mins(15), "state_db_repair");
    let mut report = Report::default();
    match try_repair(wait, path, options, with_backup, &mut report.backup) {
        Ok(strategy) => report.strategy = Some(strategy),
        Err(stopped) => report.error = Some(stopped.reason),
    }
    report
}

fn try_repair(
    wait: Duration,
    path: &Path,
    options: &StoreOptions,
    with_backup: bool,
    backup: &mut Option<PathBuf>,
) -> Result<&'static str, Stopped> {
    if !path.exists() {
        let reason = format!("{} does not exist", show_path(path));
        return Err(Stopped::by(reason, None));
    }
    let Some(_lock) = lock(path, wait) else {
        // The other program can have repaired the file.
        if check(path) == Health::Works {
            return Ok("repaired_by_other_process");
        }
        let reason = "could not obtain the state.db repair lock (held by another process, or the lock file was \
                      unopenable); skipped schema surgery to avoid racing a concurrent repairer";
        return Err(Stopped::by(reason.to_owned(), None));
    };
    if attempts::are_used_up(path) {
        let (shown, log) = attempts::used_up_texts(path, options);
        return Err(Stopped::new_split("skipped", shown, &log, None));
    }
    if is_in_use(path, options) {
        let reason = "a live writer still holds state.db; skipped schema surgery to avoid tearing b-tree pages under a \
                      concurrent writer. Stop the gateway (hermes gateway stop) and retry.";
        return Err(Stopped::new("skipped", reason.to_owned(), None));
    }
    let journal = connect(path, BUSY_TIMEOUT)
        .ok()
        .and_then(|conn| journal::present_mode(&conn).ok().flatten());
    let repaired = repair_locked(path, options, journal.as_ref(), with_backup, backup);
    match &repaired {
        Ok(_) => attempts::forget(path),
        Err(stopped) if stopped.is_a_try => attempts::count(path),
        Err(_) => {}
    }
    repaired
}

/// Why the file is as it was before.
#[derive(Debug, PartialEq, Eq)]
struct Stopped {
    reason: String,
    /// The damage is too large. After some tries, there is no reason to try again. Without this, something else is wrong,
    /// for example a full disk, and a later try can work.
    is_a_try: bool,
}

impl Stopped {
    /// Writes the reason into the log. Only damage counts as a try.
    fn new(verb: &str, reason: String, cause: Option<&rusqlite::Error>) -> Self {
        error!(target: LOG, "state.db repair {verb}: {reason}");
        Self::by(reason, cause)
    }

    /// Writes `log_reason` (Hermes parity per `ferrmes-3fk`) to the log while returning `reason`
    /// (ferrmes-branded) for user-facing display.
    fn new_split(
        verb: &str,
        reason: String,
        log_reason: &str,
        cause: Option<&rusqlite::Error>,
    ) -> Self {
        error!(target: LOG, "state.db repair {verb}: {log_reason}");
        Self::by(reason, cause)
    }

    fn by(reason: String, cause: Option<&rusqlite::Error>) -> Self {
        let is_a_try = matches!(
            cause.and_then(rusqlite::Error::sqlite_error_code),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        );
        Self { reason, is_a_try }
    }
}

/// Without the lock, two programs could change the list of tables at the same time.
fn lock(path: &Path, wait: Duration) -> Option<FileLock> {
    let lock_path = beside(path, ".repair.lock");
    let shown = show_path(&lock_path);
    match try_as_owner(&lock_path, "state.db repair lock", wait) {
        Ok(lock) => return Some(lock),
        Err(NoLock::Failed) => {}
        Err(NoLock::CannotOpen(error)) => warn!(
            target: LOG,
            "Could not open state.db repair lock {shown} ({}) — skipping schema surgery rather than running it without \
             cross-process authority.",
            os_error(&error, &[&lock_path]),
        ),
        Err(NoLock::Busy(owner)) => warn!(
            target: LOG,
            "state.db repair lock {shown} held by another process for more than {}s — skipping schema surgery in this \
             process to avoid racing the repairer. Recorded holder: {owner}.",
            wait.as_secs(),
        ),
    }
    None
}

/// `SQLite` cannot see a program that only reads, and it cannot ask a damaged file. So the open files count first.
pub(crate) fn is_in_use(path: &Path, options: &StoreOptions) -> bool {
    if !foreign_holders(path, options.home.as_deref()).is_empty() {
        return true;
    }
    match connect_alone(path, "BEGIN IMMEDIATE") {
        Ok(_) => false,
        Err(error) => is_lock(&error),
    }
}

fn connect(path: &Path, busy_timeout: Duration) -> rusqlite::Result<LiveConnection> {
    let conn = LiveConnection::open(path)?;
    conn.busy_timeout(busy_timeout)?;
    make_durable(&conn);
    Ok(conn)
}

pub(crate) fn try_open(path: &Path) -> rusqlite::Result<()> {
    connect(path, BUSY_TIMEOUT).map(drop)
}

/// macOS needs a full sync, or a crash can leave half of a page. With a damaged list of tables this fails, so each step
/// that writes the complete file does it again.
fn make_durable(conn: &Connection) {
    if cfg!(target_os = "macos") {
        sync_completely(conn).ok();
    }
}

fn sync_completely(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA checkpoint_fullfsync=1; PRAGMA synchronous=FULL")
}

/// While the connection is open, no other program can use the file.
pub(crate) fn connect_alone(path: &Path, begin: &str) -> rusqlite::Result<LiveConnection> {
    let conn = connect(path, Duration::ZERO)?;
    for statement in ["PRAGMA locking_mode=EXCLUSIVE", begin, "ROLLBACK"] {
        conn.execute_batch(statement)?;
    }
    Ok(conn)
}

/// Copies a file that another program can use. A look at the file has no limit for its time, but a repair has one.
pub(crate) fn copy_to(from: &Connection, to: &Path) -> Result<(), StoreError> {
    const PAUSE: Duration = Duration::from_millis(250);

    let mut to = connect(to, BUSY_TIMEOUT)?;
    // One step takes all pages: a write of another program would start more than one step again.
    Backup::new(from, &mut to)?.run_to_completion(i32::MAX, PAUSE, None)?;
    Ok(())
}

fn repair_locked(
    path: &Path,
    options: &StoreOptions,
    journal: Option<&JournalMode>,
    with_backup: bool,
    backup: &mut Option<PathBuf>,
) -> Result<&'static str, Stopped> {
    let scratch = beside(path, ".repair-scratch");
    remove_database(&scratch).map_err(|failures| {
        let reason =
            format!("could not remove a stale repair snapshot before probing state.db: {failures}");
        Stopped::new("aborted", reason, None)
    })?;
    // Another program can have repaired the file while this one waited for the lock.
    match check(path) {
        Health::Works => return Ok("already_healthy"),
        Health::Damaged { .. } => {}
        Health::Unknown(reason) => {
            let reason = format!("could not check state.db before repair: {reason}");
            return Err(Stopped::new("aborted", reason, None));
        }
    }
    if with_backup {
        let saved = backup::save_with_log(path).map_err(|(shown, log)| {
            let shown = format!(
                "pre-repair backup refused; aborting schema repair to avoid mutating the only copy of the damaged DB: \
                 {shown}"
            );
            let log = format!(
                "pre-repair backup refused; aborting schema repair to avoid mutating the only copy of the damaged DB: \
                 {log}"
            );
            Stopped::new_split("aborted", shown, &log, None)
        })?;
        *backup = Some(saved);
    }
    // The backup is complete, so nothing opens the file without `SQLite` from here on.
    let mut guard = connect_alone(path, "BEGIN EXCLUSIVE").map_err(|error| {
        let reason = format!(
            "could not acquire exclusive state.db repair ownership; skipped schema surgery to avoid overwriting a \
             concurrent writer. Stop the gateway and retry: {}",
            sqlite_message(&error)
        );
        Stopped::new("skipped", reason, Some(&error))
    })?;
    if let Some((shown, log)) = backup::no_space_for_repair_with_log(path) {
        return Err(Stopped::new_split("aborted", shown, &log, None));
    }
    let result = repair_copy(path, &scratch, &mut guard, backup.as_deref());
    if result.is_ok() {
        restore_journal(path, options, journal, &guard);
    }
    if let Err(failures) = remove_database(&scratch) {
        warn!(target: LOG, "Could not remove state.db repair snapshot after repair: {failures}");
    }
    result
}

fn repair_copy(
    path: &Path,
    scratch: &Path,
    guard: &mut LiveConnection,
    backup: Option<&Path>,
) -> Result<&'static str, Stopped> {
    let shown = show_path(path);
    let staged = connect(scratch, BUSY_TIMEOUT)
        .map_err(copy::Error::from)
        .and_then(|mut to| copy::copy(path, guard, &mut to));
    staged.map_err(|error| {
        let reason =
            format!("could not stage a complete SQLite repair snapshot of {shown}: {error}");
        Stopped::new("aborted", reason, error.of_sqlite())
    })?;
    let repaired = steps::run(scratch).and_then(|step| {
        // The file itself stays, because other programs could still have the old one open after an exchange.
        connect(scratch, BUSY_TIMEOUT)
            .map_err(copy::Error::from)
            .and_then(|from| copy::copy(scratch, &from, guard))
            .map_err(|error| {
                error!(target: LOG, "state.db repair promotion failed: {error}");
                let reason =
                    format!("repaired snapshot could not be promoted transactionally: {error}");
                Stopped::by(reason, error.of_sqlite())
            })?;
        warn!(
            target: LOG,
            "state.db repaired via '{step}' and promoted transactionally: {shown}",
        );
        Ok(step)
    });
    if repaired.is_err() {
        let backup = backup.map_or_else(|| "None".to_owned(), |path| show_path(path).to_string());
        error!(
            target: LOG,
            "state.db schema repair could not recover {shown} automatically (no committed canonical data was modified or \
             lost; backup: {backup}); manual restore from backup may be required.",
        );
    }
    repaired
}

/// A new file has no write-ahead log. This uses the connection that holds the file, because a new one could make a second
/// log.
pub(crate) fn restore_journal(
    path: &Path,
    options: &StoreOptions,
    before: Option<&JournalMode>,
    conn: &Connection,
) {
    let label = path.file_name().unwrap_or_default().to_string_lossy();
    match (
        journal::choose(conn, &label, &options.database.now()),
        before,
    ) {
        (Ok(after), Some(before)) if after != *before => {
            let before = str_repr(before.to_string().as_str());
            warn!(
                target: LOG,
                "state.db repair changed journal_mode {before} -> {} (pre-surgery probe {before}; restore resolved through \
                 apply_wal_with_fallback per database.journal_mode and the WAL-reset gate)",
                str_repr(after.to_string().as_str()),
            );
        }
        (Ok(_), _) => {}
        (Err(error), _) => warn!(
            target: LOG,
            "state.db repair at {}: post-surgery journal-mode restore failed ({error}); verify with PRAGMA journal_mode \
             on the next open",
            show_path(path),
        ),
    }
}

/// The database and the files beside it. Some of them can be missing.
fn all_files(path: &Path) -> impl Iterator<Item = PathBuf> {
    let side_files = SIDE_FILES.map(|suffix| beside(path, suffix));
    [path.to_owned()].into_iter().chain(side_files)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The error names each file that is still there.
fn remove_database(path: &Path) -> Result<(), String> {
    let failures: Vec<_> = all_files(path)
        .filter_map(|file| {
            let error = remove(&file).err()?;
            Some(format!(
                "{}: {}",
                show_path(&file),
                os_error(&error, &[&file])
            ))
        })
        .collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use crate::testing::is_alone;

    use super::*;

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn failed_repair_preserves_the_original_and_backup() -> Result<(), Box<dyn std::error::Error>> {
        if !is_alone("repair::tests::failed_repair_preserves_the_original_and_backup") {
            return Ok(());
        }
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let open = || crate::Store::open_alone(&path, StoreOptions::default());
        drop(open()?);
        Connection::open(&path)?.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA writable_schema=ON;
             UPDATE sqlite_master SET sql = 'CREATE TABLE sessions (' WHERE name = 'sessions'",
        )?;
        let original = fs::read(&path)?;
        assert!(matches!(open(), Err(crate::StoreError::Sqlite(_))));
        assert_eq!(fs::read(&path)?, original);
        let backup = fs::read_dir(home.path())?
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .find(|file| {
                file.file_name()
                    .as_encoded_bytes()
                    .starts_with(b"state.db.malformed-backup-")
            })
            .unwrap();
        assert_eq!(fs::read(backup.path())?, original);
        Ok(())
    }

    /// Source: `test_repair_skips_surgery_while_another_process_holds_the_lock` and
    /// `test_repair_reports_success_when_the_holder_already_healed_the_db` in `test_state_db_malformed_repair.py` of Hermes.
    #[test]
    fn a_repair_that_gets_no_lock_only_looks_at_the_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let options = StoreOptions::default();
        drop(crate::Store::open_alone(&path, options.clone()).unwrap());
        let _other = lock(&path, Duration::ZERO).unwrap();
        let repair = || repair_for(Duration::ZERO, &path, &options, true);
        let healed = repair();
        assert_eq!(healed.strategy, Some("repaired_by_other_process"));

        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA writable_schema=ON;
             UPDATE sqlite_master SET sql = 'CREATE TABLE sessions (' WHERE name = 'sessions'",
        )
        .unwrap();
        drop(conn);
        let damaged = repair();
        assert_eq!((damaged.strategy, damaged.backup), (None, None));
        let error = damaged.error.unwrap();
        assert!(
            error.starts_with("could not obtain the state.db repair lock"),
            "{error}"
        );
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn failed_repair_preserves_a_wal_only_row() -> Result<(), Box<dyn std::error::Error>> {
        use rusqlite::config::DbConfig;

        if !is_alone("repair::tests::failed_repair_preserves_a_wal_only_row") {
            return Ok(());
        }
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let open = || crate::Store::open_alone(&path, StoreOptions::default());
        drop(open()?);
        let conn = Connection::open(&path)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE marker(value);
            PRAGMA wal_checkpoint(TRUNCATE); PRAGMA writable_schema=ON;
            BEGIN; INSERT INTO marker VALUES ('committed');
            UPDATE sqlite_master SET sql = 'CREATE TABLE sessions (' WHERE name = 'sessions'; COMMIT")?;
        drop(conn);
        let main = home.path().join("main.db");
        fs::copy(&path, &main)?;
        let count: i64 =
            Connection::open(main)?
                .query_one("SELECT count(*) FROM marker", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        assert!(matches!(open(), Err(crate::StoreError::Sqlite(_))));
        assert!(beside(&path, ".repair-attempts.json").exists());
        let conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA writable_schema=ON")?;
        let value: String = conn.query_one("SELECT value FROM marker", [], |row| row.get(0))?;
        assert_eq!(value, "committed");
        Ok(())
    }

    #[test]
    fn read_only_promotion_preserves_the_original_and_the_attempt()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let scratch = beside(&path, ".repair-scratch");
        let backup = home.path().join("backup");
        drop(crate::Store::open_alone(&path, StoreOptions::default())?);
        Connection::open(&path)?.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA writable_schema=ON;
             INSERT INTO sqlite_master SELECT * FROM sqlite_master WHERE name = 'messages_fts'",
        )?;
        fs::copy(&path, &backup)?;
        let mut guard = LiveConnection::open(&path)?;
        *guard = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        assert_eq!(
            repair_copy(&path, &scratch, &mut guard, Some(&backup)),
            Err(Stopped {
                reason: "repaired snapshot could not be promoted transactionally: attempt to write a readonly database"
                    .to_owned(),
                is_a_try: false,
            })
        );
        drop(guard);
        assert_eq!(check(&scratch), Health::Works);
        assert_eq!(fs::read(&path)?, fs::read(&backup)?);
        Ok(())
    }

    #[test]
    fn only_damage_counts_as_a_try() {
        let error = |code| rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
        for (cause, expected) in [
            (Some(error(ffi::SQLITE_CORRUPT)), true),
            (Some(error(ffi::SQLITE_NOTADB)), true),
            (Some(error(ffi::SQLITE_FULL)), false),
            (Some(error(ffi::SQLITE_BUSY)), false),
            (Some(error(ffi::SQLITE_IOERR)), false),
            (None, false),
        ] {
            let stopped = Stopped::by("the reason".to_owned(), cause.as_ref());
            assert_eq!(stopped.is_a_try, expected, "{cause:?}");
        }
        let damaged = copy::Error::from(error(ffi::SQLITE_CORRUPT));
        assert!(Stopped::by(String::new(), damaged.of_sqlite()).is_a_try);
    }

    #[test]
    fn nobody_can_write_while_the_repair_has_the_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        for journal in ["DELETE", "WAL"] {
            let other = Connection::open(&path).unwrap();
            other.pragma_update(None, "journal_mode", journal).unwrap();
            other
                .execute_batch("CREATE TABLE IF NOT EXISTS a (b)")
                .unwrap();
            drop(other);
            let guard = connect_alone(&path, "BEGIN EXCLUSIVE").unwrap();
            assert!(!crate::testing::can_write_in_other_program(&path));
            drop(guard);
            assert!(crate::testing::can_write_in_other_program(&path));
        }
    }

    #[test]
    fn a_complete_sync_has_both_settings() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "synchronous", 1).unwrap();
        sync_completely(&conn).unwrap();
        for (name, expected) in [("synchronous", 2), ("checkpoint_fullfsync", 1)] {
            let value: i64 = conn
                .pragma_query_value(None, name, |row| row.get(0))
                .unwrap();
            assert_eq!(value, expected, "{name}");
        }
    }
}
