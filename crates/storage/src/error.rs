use std::{io, path::PathBuf, time::Duration};

use ferrmes_types::{JsonError, MessageId, SessionId};
use rusqlite::{ErrorCode, ffi};
use rustix::io::Errno;

/// Why a storage operation failed. A batch can report an error after committing its write.
///
/// `Display` renders ferrmes-branded messages for user-facing surfaces, while [`Self::log_message`]
/// returns the Hermes-verbatim text for log parity (`ferrmes-3fk`).
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(
        "live-system guard: test attempted to open production state.db at {} (under real Hermes root {}). Tests must run \
         against a temporary HERMES_HOME — pass an explicit tmp db_path or let the hermetic conftest redirect HERMES_HOME. \
         If this test genuinely needs the live database, mark it with @pytest.mark.live_system_guard_bypass — or, for a \
         spawned child process, export HERMES_STATE_DB_GUARD_BYPASS=1 in its environment.",
        crate::hermes_format::show_path(.path), crate::hermes_format::show_path(.root)
    )]
    TestRun { path: PathBuf, root: PathBuf },
    #[error("{}", crate::hermes_format::os_error(source, &[path]))]
    File { path: PathBuf, source: io::Error },
    #[error(
        "Named profile home does not exist: {}. Create the profile explicitly before using it.",
        crate::hermes_format::show_path(.0)
    )]
    NoProfileHome(PathBuf),
    /// Restore cannot prove that the canonical destination epoch will not be reused.
    #[error("Cannot read the canonical runtime epoch at {}; refusing in-place restore. Use `hermes sessions recover --source <snapshot> --output <separate-path>` to salvage transcripts into a separate output.", crate::hermes_format::show_path(.path))]
    RestoreEpoch { path: PathBuf, source: Box<Self> },
    #[error("restore_from needs a writable store admin for {}", crate::hermes_format::show_path(.0))]
    ReadOnlyRestore(PathBuf),
    #[error("{0}")]
    Backup(String),
    #[error("{0}")]
    NotWritable(String),
    #[error("{shown}")]
    NoDatabase { shown: String, log: String },
    #[error(
        "could not verify journal mode before applying configured journal_mode=delete (database is locked — possible \
         concurrent openers); refusing to downgrade a database this process does not exclusively own"
    )]
    JournalUnknown,
    #[error("could not set configured journal_mode=delete (got {0})")]
    JournalNotSet(String),
    #[error("{REPLACED}")]
    Replaced,
    #[error("{LOG_LOST}")]
    LogLost,
    #[error("{DAMAGED} (cause: {0})")]
    Damaged(String),
    #[error("{0}")]
    LogNotSaved(String),
    #[error("invalid literal for int() with base 16: {}", crate::hermes_format::repr::str_repr(.0.as_str()))]
    InvalidGeneration(String),
    #[error("invalid literal for int() with base 10: {0}")]
    InvalidNumber(String),
    /// A value of another type than Hermes expects. The text is the one of Python.
    #[error("{0}")]
    WrongType(String),
    #[error("Python int too large to convert to SQLite INTEGER")]
    TooLarge,
    #[error("there is no chat `{0}`")]
    NoSession(SessionId),
    #[error("the chat `{0}` was deleted, and a deleted chat does not come back")]
    Retired(SessionId),
    #[error("the chat `{session}` ended when ferrmes made it shorter. The continuation is `{tip}`")]
    ClosedByCompression { session: SessionId, tip: SessionId },
    /// The gateway has a record of work for the chat, so the chat cannot go to another file.
    #[error("{0} has gateway admission/worker history; not moved")]
    Ledgered(String),
    #[error("another program works on the chat `{0}`")]
    InUse(SessionId),
    /// The gateway ended in the middle of a turn of the chat, and nobody knows what this turn did.
    #[error("unknown_execution")]
    LostTurn,
    /// Nobody has to say what happens with this turn, or it has another number.
    #[error("stale_generation")]
    NotLost,
    #[error("a whole number as content must fit into 64 bits with a sign")]
    ContentIntegerOutOfRange,
    #[error("an id or a provider text has half of a surrogate pair, and the file cannot keep it")]
    HalfCharacter,
    #[error("row {} no longer holds the pruned tool message", .0.get())]
    RowMoved(MessageId),
    #[error("a skipped batch message has no row address")]
    MissingBatchAddress,
    #[error("a session counter is not an integer")]
    InvalidInteger,
    #[error("an infinite session counter cannot be converted to an integer")]
    InfiniteInteger,
    #[error("a message needs the name of a role")]
    NoRole,
    #[error("database is locked")]
    Locked,
    #[error(
        "database is locked (another ferrmes process held the state.db write lock for over {}s — likely a long \
         maintenance operation such as VACUUM, a large WAL checkpoint, or an older pre-update process; the database \
         itself is healthy)",
        .waited.as_secs()
    )]
    WriteLocked { waited: Duration },
    #[error("database is locked (in-process state.db writer mutex exceeded write patience)")]
    WriterInUse,
    #[error(
        "database is locked (writer mutex unavailable for a read of {file} after {}s)",
        .waited.as_secs()
    )]
    WriterInUseForRead { file: String, waited: Duration },
    /// A read-only open found a table or a column missing. Only an open that writes can add it.
    #[error("{0}")]
    MissingParts(String),
    #[error("{0}{DAMAGED} (cause: {1})")]
    ReopenRefused(String, String),
    #[error(
        "state.db connection was closed while a {work} was still in flight (a session-teardown path called close() \
         before this worker finished — #94736) and the automatic reopen failed: {reason}"
    )]
    ReopenFailed {
        work: &'static str,
        #[source]
        reason: Box<Self>,
    },
    /// `persistence.provider` of `config.yaml` names storage that nobody made.
    #[error(
        "unknown persistence provider {} for {} (known: sqlite)",
        crate::hermes_format::repr::str_repr(.provider.as_str()),
        crate::hermes_format::show_path(.home)
    )]
    UnknownProvider { provider: String, home: PathBuf },
    #[error("state_meta {0} must be non-empty")]
    EmptyKey(&'static str),
    #[error("{}", sqlite_message(.0))]
    Sqlite(#[source] rusqlite::Error),
    #[error("state.db has JSON that ferrmes cannot read either")]
    Json(#[from] JsonError),
}

pub(crate) const REPLACED: &str = "FATAL: state.db was replaced underneath the gateway; refusing further writes to this \
    file. Divert transcripts to sessions/<id>.jsonl (and the gateway pending_messages spool) and restore or reopen \
    after operator intervention.";
pub(crate) const LOG_LOST: &str = "FATAL: session storage stopped writing because another ferrmes process still holds a \
    deleted state.db-wal or state.db-shm inode (an old copy of the write-ahead log). Nothing is lost: quit every ferrmes \
    process on this profile (Desktop app, gateway, dashboard, cron), run `ferrmes doctor` (it names the processes still \
    holding the log), then start ferrmes again. Do not delete the WAL yourself and do not run `ferrmes doctor --fix` \
    while they are running. Detail: the path names a different \
    (or missing) generation than the one this process holds open; opening or writing through it would mint a second \
    WAL (split-brain). database.journal_mode: delete is operator containment, not a new default.";
/// Exact Hermes log line for `hermes_state` log parity (`ferrmes-3fk`).
pub(crate) const LOG_LOST_LOG: &str = "FATAL: session storage stopped writing because another Hermes process still holds a \
    deleted state.db-wal or state.db-shm inode (an old copy of the write-ahead log). Nothing is lost: quit every Hermes \
    process on this profile (Desktop app, gateway, dashboard, cron), run `hermes doctor` (it names the processes still \
    holding the log), then start Hermes again. Do not delete the WAL yourself and do not run `hermes doctor --fix` \
    while they are running. Guide: \
    https://hermes-agent.nousresearch.com/docs/user-guide/session-storage-recovery Detail: the path names a different \
    (or missing) generation than the one this process holds open; opening or writing through it would mint a second \
    WAL (split-brain). database.journal_mode: delete is operator containment, not a new default.";
const DAMAGED: &str = "FATAL: state.db reported structural corruption (database disk image is malformed outside the FTS \
    shadow tables) on a live handle; refusing further writes, automatic reopen, and the close-time WAL checkpoint on \
    this file. Stop the gateway, then run `ferrmes sessions recover --source <state.db> --inspect-only` or restore a \
    snapshot. Unwritten transcripts are diverted to sessions/<id>.jsonl (and the gateway pending_messages spool).";
/// Exact Hermes log text for [`StoreError::Damaged`] and [`StoreError::ReopenRefused`] (`ferrmes-3fk`).
const DAMAGED_LOG: &str = "FATAL: state.db reported structural corruption (database disk image is malformed outside the FTS \
    shadow tables) on a live handle; refusing further writes, automatic reopen, and the close-time WAL checkpoint on \
    this file. Stop the gateway, then run `hermes sessions recover --source <state.db> --inspect-only` or restore a \
    snapshot. Unwritten transcripts are diverted to sessions/<id>.jsonl (and the gateway pending_messages spool).";

impl StoreError {
    /// Returns the Hermes-verbatim log message for this error (`ferrmes-3fk`), while `Display`
    /// renders the ferrmes-branded message for user-facing surfaces.
    #[must_use]
    pub fn log_message(&self) -> String {
        match self {
            Self::WriteLocked { waited } => format!(
                "database is locked (another Hermes process held the state.db write lock for over {}s — likely a long \
                 maintenance operation such as VACUUM, a large WAL checkpoint, or an older pre-update process; the database \
                 itself is healthy)",
                waited.as_secs()
            ),
            Self::ReopenRefused(prefix, cause) => format!("{prefix}{DAMAGED_LOG} (cause: {cause})"),
            Self::Damaged(cause) => format!("{DAMAGED_LOG} (cause: {cause})"),
            Self::LogLost => LOG_LOST_LOG.to_owned(),
            Self::ClosedByCompression { session, tip } => format!(
                "the chat `{session}` ended when Hermes made it shorter. The continuation is `{tip}`"
            ),
            Self::Json(_) => "state.db has JSON that Hermes cannot read either".to_owned(),
            Self::ReopenFailed { work, reason } => format!(
                "state.db connection was closed while a {work} was still in flight (a session-teardown path called close() \
                 before this worker finished — #94736) and the automatic reopen failed: {}",
                reason.log_message()
            ),
            Self::NotWritable(text) => text.replacen(
                "ferrmes needs read-write access to open the database.",
                "Hermes needs read-write access to open the database.",
                1,
            ),
            Self::NoDatabase { log, .. } => log.clone(),
            other => other.to_string(),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        if is_lock(&error) {
            Self::Locked
        } else {
            Self::Sqlite(error)
        }
    }
}

/// What is wrong when `SQLite` refuses the work. Hermes has an exception for each of these, and its callers act on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqliteProblem {
    /// The disk is full, or this user may not store more.
    DiskFull,
    /// Others use the file. The same work can succeed later.
    Busy,
    /// The disk failed. The same work can succeed later.
    DiskError,
    /// A search index is damaged, and the chats are not.
    DamagedIndex,
    /// The list of the tables is damaged, so each statement fails.
    DamagedSchema,
    /// The file is damaged, or a value that the work needs.
    Damaged,
    CannotOpen,
    /// The same work fails each time.
    Permanent,
}

impl StoreError {
    /// The problem behind [`StoreError::Sqlite`]. If another user keeps the file or its connection busy, this is
    /// [`SqliteProblem::Busy`]. A failed open after a close has the problem of its reason, or [`SqliteProblem::Permanent`]
    /// if the reason has none. Each other error says what is wrong by itself, and gives `None`.
    #[must_use]
    pub fn sqlite_problem(&self) -> Option<SqliteProblem> {
        match self {
            Self::Sqlite(error) => Some(sqlite_problem(error)),
            Self::Locked
            | Self::WriteLocked { .. }
            | Self::WriterInUse
            | Self::WriterInUseForRead { .. } => Some(SqliteProblem::Busy),
            // Its text has the text of the reason, and the text decides.
            Self::ReopenFailed { reason, .. } => {
                Some(reason.sqlite_problem().unwrap_or(SqliteProblem::Permanent))
            }
            _ => None,
        }
    }

    /// Whether Hermes gets an `OperationalError` here. A search goes on after it.
    pub(crate) fn is_operational(&self) -> bool {
        self.name_in_python() == "OperationalError"
    }

    /// Nobody can open the file. A file that opens and then is no database is another problem: `sqlite3.connect` of
    /// Python does not see it.
    #[must_use]
    pub fn is_of_opening(&self) -> bool {
        match self {
            Self::File { .. } => true,
            Self::Sqlite(error) => error.sqlite_error_code() == Some(ErrorCode::CannotOpen),
            _ => false,
        }
    }

    /// The name of the exception and its text, as Hermes writes them.
    pub(crate) fn in_python(&self) -> String {
        format!("{}: {self}", self.name_in_python())
    }

    /// The name of the exception and its Hermes-verbatim log text (`ferrmes-3fk`).
    pub(crate) fn in_python_log(&self) -> String {
        format!("{}: {}", self.name_in_python(), self.log_message())
    }

    /// The name of the exception that Hermes raises here. Some texts for the user start with it.
    #[must_use]
    pub fn name_in_python(&self) -> &'static str {
        match self {
            Self::Sqlite(error) => match error.sqlite_error_code() {
                Some(ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch) => "IntegrityError",
                _ if is_operational(error) => "OperationalError",
                _ => "DatabaseError",
            },
            Self::NoSession(_) => "IntegrityError",
            Self::File { source, .. } => os_error_name(source),
            Self::InvalidGeneration(_)
            | Self::InvalidNumber(_)
            | Self::UnknownProvider { .. }
            | Self::EmptyKey(_)
            | Self::Json(_) => "ValueError",
            Self::WrongType(_) => "TypeError",
            Self::TooLarge => "OverflowError",
            Self::NoProfileHome(_) => "FileNotFoundError",
            Self::NoDatabase { .. } => "DatabaseError",
            Self::Locked
            | Self::WriteLocked { .. }
            | Self::NotWritable(_)
            | Self::JournalUnknown
            | Self::JournalNotSet(_)
            | Self::ReopenFailed { .. } => "OperationalError",
            Self::WriterInUse => "WriterMutexTimeout",
            Self::WriterInUseForRead { .. } => "StoreContention",
            Self::MissingParts(_) => "DeclarativeDrift",
            Self::TestRun { .. } | Self::Backup(_) => "RuntimeError",
            Self::RestoreEpoch { .. } => "OSError",
            Self::ReadOnlyRestore(_) => "PermanentStoreError",
            Self::Replaced => "StateDbReplacedError",
            Self::LogLost => "DeletedWalGenerationError",
            Self::Damaged(_) | Self::ReopenRefused(..) => "StateDbCorruptError",
            Self::LogNotSaved(_) => "RetiredGenerationCaptureError",
            _ => "RuntimeStoreError",
        }
    }
}

/// Python makes a class of its own from some numbers of the system (PEP 3151).
fn os_error_name(error: &io::Error) -> &'static str {
    let number = error.raw_os_error().map(Errno::from_raw_os_error);
    match number {
        Some(Errno::EXIST) => "FileExistsError",
        Some(Errno::NOENT) => "FileNotFoundError",
        Some(Errno::ACCESS | Errno::PERM) => "PermissionError",
        Some(Errno::NOTDIR) => "NotADirectoryError",
        Some(Errno::ISDIR) => "IsADirectoryError",
        Some(Errno::AGAIN | Errno::ALREADY | Errno::INPROGRESS) => "BlockingIOError",
        Some(Errno::INTR) => "InterruptedError",
        Some(Errno::TIMEDOUT) => "TimeoutError",
        _ => "OSError",
    }
}

/// Whether an error with this text is one of a full disk for Hermes.
#[must_use]
pub fn says_disk_full(text: &str) -> bool {
    const DISK_FULL: [&str; 7] = [
        "no space left on device",
        "not enough space",
        "database or disk is full",
        "disk full",
        "full disk",
        "enospc",
        "disk quota exceeded",
    ];
    let text = text.to_lowercase();
    DISK_FULL.iter().any(|part| text.contains(part))
}

/// Whether an error with this text, in small letters, is about damage of the file.
pub(crate) fn says_damage(text: &str) -> bool {
    const DAMAGE: [&str; 3] = ["malformed", "not a database", "database corruption"];
    DAMAGE.iter().any(|part| text.contains(part))
}

/// Hermes looks into the text for most kinds, so JSON that is "malformed" is damage too, and a trigger can give each text.
pub(crate) fn sqlite_problem(error: &rusqlite::Error) -> SqliteProblem {
    let text = sqlite_message(error).to_lowercase();
    let has = |part: &&str| text.contains(*part);
    if says_disk_full(&text) {
        SqliteProblem::DiskFull
    } else if is_lock(error) || is_out_of_rows(error) {
        SqliteProblem::Busy
    } else if has(&"disk i/o error") {
        SqliteProblem::DiskError
    } else if is_index_damage(error) {
        SqliteProblem::DamagedIndex
    } else if is_schema_damage(error) {
        SqliteProblem::DamagedSchema
    } else if says_damage(&text) {
        SqliteProblem::Damaged
    } else if has(&"unable to open database file") {
        SqliteProblem::CannotOpen
    } else {
        SqliteProblem::Permanent
    }
}

pub(crate) fn is_disk_error(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::SystemIoFailure)
}

/// `SQLite` can give this error for a short time when many programs write.
pub(crate) fn is_out_of_rows(error: &rusqlite::Error) -> bool {
    sqlite_message(error)
        .to_lowercase()
        .contains("no more rows available")
}

/// Another connection holds the file. This is no damage, also if `SQLite` has another text for it.
pub(crate) fn is_lock(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

/// The text that `SQLite` has for the error, as Hermes shows it. `rusqlite` adds the statement or the path to some errors,
/// and has a text of its own for an error of a [`Backup`](rusqlite::backup::Backup).
pub(crate) fn sqlite_message(error: &rusqlite::Error) -> String {
    let text = match error {
        rusqlite::Error::MultipleStatement => "You can only execute one statement at a time.",
        rusqlite::Error::SqlInputError { msg, .. } => return msg.clone(),
        rusqlite::Error::SqliteFailure(error, _) if error.code == ErrorCode::CannotOpen => {
            "unable to open database file"
        }
        rusqlite::Error::SqliteFailure(error, None) => match error.code {
            ErrorCode::DatabaseCorrupt => "database disk image is malformed",
            ErrorCode::NotADatabase => "file is not a database",
            ErrorCode::DatabaseBusy => "database is locked",
            ErrorCode::SystemIoFailure => "disk I/O error",
            ErrorCode::DiskFull => "database or disk is full",
            ErrorCode::ReadOnly => "attempt to write a readonly database",
            _ => return error.to_string(),
        },
        error => return error.to_string(),
    };
    text.to_owned()
}

/// Python maps these result codes to `OperationalError`. A read can still report damage through the error message.
/// Hermes goes on after some of them.
pub(crate) fn is_operational(error: &rusqlite::Error) -> bool {
    let code = match error {
        // For example a column that is missing. `rusqlite` knows the place in the statement, and does not give the code.
        rusqlite::Error::SqlInputError { error, .. } => Some(error.code),
        error => error.sqlite_error_code(),
    };
    matches!(
        code,
        Some(
            ErrorCode::Unknown
                | ErrorCode::PermissionDenied
                | ErrorCode::OperationAborted
                | ErrorCode::DatabaseBusy
                | ErrorCode::DatabaseLocked
                | ErrorCode::ReadOnly
                | ErrorCode::OperationInterrupted
                | ErrorCode::SystemIoFailure
                | ErrorCode::DiskFull
                | ErrorCode::CannotOpen
                | ErrorCode::FileLockingProtocolFailed
                | ErrorCode::SchemaChanged
        )
    )
}

/// Goes on without the value after an [operational](is_operational) error. Other errors stay.
pub(crate) fn if_it_works<T>(result: rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
    match result {
        Err(error) if is_operational(&error) => Ok(None),
        result => result.map(Some),
    }
}

/// The damage is only in a search index. `SQLite` has an own number for it.
pub(crate) fn is_index_damage(error: &rusqlite::Error) -> bool {
    error
        .sqlite_error()
        .is_some_and(|error| error.extended_code.get() == ffi::SQLITE_CORRUPT_VTAB)
}

/// The file itself is damaged, or it is no database. This ends all writes of a store.
pub(crate) fn is_file_damage(error: &rusqlite::Error) -> bool {
    let code = error.sqlite_error_code();
    matches!(
        code,
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    ) && !is_index_damage(error)
}

/// `SQLite` cannot read the list of the tables, so each statement fails.
pub(crate) fn is_schema_damage(error: &rusqlite::Error) -> bool {
    sqlite_message(error)
        .to_lowercase()
        .contains("malformed database schema")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_without_a_text_has_the_text_of_sqlite() {
        for (code, text) in [
            (ffi::SQLITE_CORRUPT, "database disk image is malformed"),
            (ffi::SQLITE_NOTADB, "file is not a database"),
            (ffi::SQLITE_BUSY, "database is locked"),
            (ffi::SQLITE_IOERR, "disk I/O error"),
            (ffi::SQLITE_FULL, "database or disk is full"),
            (ffi::SQLITE_READONLY, "attempt to write a readonly database"),
            (ffi::SQLITE_CANTOPEN, "unable to open database file"),
        ] {
            let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
            assert_eq!(sqlite_message(&error), text);
        }
    }

    /// Hermes keeps the class of the error of a failed open. Python 3.14 gave these names for the numbers.
    #[test]
    fn an_error_of_the_system_has_the_class_that_python_gives_it() {
        for (number, class) in [
            (Errno::EXIST, "FileExistsError"),
            (Errno::NOENT, "FileNotFoundError"),
            (Errno::ACCESS, "PermissionError"),
            (Errno::PERM, "PermissionError"),
            (Errno::NOTDIR, "NotADirectoryError"),
            (Errno::ISDIR, "IsADirectoryError"),
            (Errno::AGAIN, "BlockingIOError"),
            (Errno::ALREADY, "BlockingIOError"),
            (Errno::INPROGRESS, "BlockingIOError"),
            (Errno::INTR, "InterruptedError"),
            (Errno::TIMEDOUT, "TimeoutError"),
            (Errno::NOSPC, "OSError"),
        ] {
            let error = StoreError::File {
                path: "state.db".into(),
                source: number.into(),
            };
            assert_eq!(error.name_in_python(), class);
        }
    }

    #[test]
    fn no_database_shows_ferrmes_and_logs_hermes_keeping_ferrmes_in_path() {
        let shown = "state.db was empty or damaged (0 bytes) and has been left in place (it could not be moved aside); \
             ferrmes started with a fresh, empty session database. To bring old sessions back, run `ferrmes sessions \
             recover --source /tmp/ferrmes-profile/state.db --inspect-only`, or restore a snapshot with `/snapshot list` \
             then `/snapshot restore <id>` (terminal `hermes` chat only).";
        let log = "state.db was empty or damaged (0 bytes) and has been left in place (it could not be moved aside); \
             Hermes started with a fresh, empty session database. To bring old sessions back, run `hermes sessions \
             recover --source /tmp/ferrmes-profile/state.db --inspect-only`, or restore a snapshot with `/snapshot list` \
             then `/snapshot restore <id>` (terminal `hermes` chat only).";
        let error = StoreError::NoDatabase {
            shown: shown.to_owned(),
            log: log.to_owned(),
        };
        assert_eq!(error.to_string(), shown);
        assert_eq!(error.log_message(), log);
        assert_eq!(error.name_in_python(), "DatabaseError");
    }
}
