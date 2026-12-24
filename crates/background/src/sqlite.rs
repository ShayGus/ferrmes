//! Databases of Hermes beside `state.db`, opened as `sqlite_support.open_db` does.
//!
//! The library is newer than the one with the fault in WAL files, so the steps of Hermes for that fault are not here.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    thread,
    time::Duration,
};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files,
    rules::{
        HermesError,
        live::Live,
        log::blocking,
        values::{Plain, Truth},
    },
};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Params, Row, TransactionBehavior,
    types::{Value as Cell, ValueRef},
};
use serde_json::{Map, Value, json};

use crate::cron::log_to;

const WAL_SIZE_LIMIT: u32 = 64 * 1024 * 1024;
/// The files of a computer that another virtual computer also uses. Its shared memory is not the same one.
const CROSS_VM: [&str; 6] = [
    "virtiofs",
    "fuse.virtiofs",
    "9p",
    "9p2000",
    "9p2000.l",
    "9p2000.u",
];
const NETWORK: [&str; 8] = [
    "nfs",
    "nfs4",
    "cifs",
    "smb",
    "smb2",
    "smb3",
    "sshfs",
    "fuse.sshfs",
];

/// The lines of the log that a program writes only one time for each file.
static TOLD: LazyLock<Mutex<BTreeSet<(Note, String)>>> = LazyLock::new(Mutex::default);

/// An error of the database, or one that the work itself has.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Hermes(#[from] HermesError),
}

pub type Step<T> = Result<T, Problem>;

impl From<Problem> for HermesError {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Database(error) => database_error(&error),
            Problem::Hermes(error) => error,
        }
    }
}

/// The error as the `sqlite3` module of Python has it.
pub fn database_error(error: &rusqlite::Error) -> HermesError {
    let rusqlite::Error::SqliteFailure(code, text) = error else {
        return HermesError::new("sqlite3:InterfaceError", error.to_string());
    };
    let class = match code.code {
        ErrorCode::InternalMalfunction | ErrorCode::NotFound => "sqlite3:InternalError",
        ErrorCode::OutOfMemory => "builtins:MemoryError",
        ErrorCode::TooBig => "sqlite3:DataError",
        ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch => "sqlite3:IntegrityError",
        ErrorCode::ApiMisuse | ErrorCode::ParameterOutOfRange => "sqlite3:InterfaceError",
        ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => "sqlite3:DatabaseError",
        _ => "sqlite3:OperationalError",
    };
    let text = text.clone().unwrap_or_else(|| code.to_string());
    HermesError::new(class, text).with("sqlite_errorcode", code.extended_code)
}

/// `sqlite3.OperationalError(text)`.
pub fn operational(text: impl Into<Value>) -> HermesError {
    HermesError::new("sqlite3:OperationalError", text)
}

/// A line of the log about a file, one time in a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Note {
    DeleteOverridden,
    Upgraded,
    Fallback,
    BothFailed,
    Unknown,
    CrossVm,
    CrossVmWal,
    NetworkWal,
    NetworkNew,
}

impl Note {
    const fn level(self) -> &'static str {
        match self {
            Self::DeleteOverridden | Self::Fallback | Self::CrossVmWal => "error",
            _ => "warning",
        }
    }
}

type Notes = Vec<(&'static str, String)>;

/// Writes the line once. `text` is the part after the name of the database.
fn note(notes: &mut Notes, kind: Note, name: &str, text: &str) {
    let key = (kind, name.to_owned());
    let mut told = TOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if told.insert(key) {
        let end = "This message fires once per process per database.";
        notes.push((kind.level(), format!("{name}: {text} {end}")));
    }
}

/// How a database is opened.
#[derive(Clone, Debug)]
pub struct Database {
    pub path: PathBuf,
    pub label: &'static str,
    pub wait: Duration,
    /// Each step is on the disk before the next one.
    pub is_full: bool,
    pub has_foreign_keys: bool,
    pub initialize: Option<fn(&Connection) -> Step<()>>,
    wants_delete: bool,
    is_chosen: bool,
}

impl Database {
    /// The database with the settings of the profile.
    pub async fn new(near: &Live<'_>, path: PathBuf, label: &'static str) -> Done<Self> {
        let settings = ask::<Plain>(near, "hermes_cli.config:load_config_readonly", json!([]));
        let mode = match except(settings.await)? {
            Ok(Plain(settings)) => settings["database"]["journal_mode"].clone(),
            Err(_) => Value::Null,
        };
        let folder = path.parent().unwrap_or(Path::new("/")).to_owned();
        // Only a file on a network needs the answer.
        let is_chosen = is_on(&folder, &NETWORK) && is_mode_chosen(near).await?;
        Ok(Self {
            path,
            label,
            wait: Duration::from_secs(5),
            is_full: false,
            has_foreign_keys: false,
            initialize: None,
            wants_delete: mode == "delete",
            is_chosen,
        })
    }

    #[must_use]
    pub const fn wait(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    #[must_use]
    pub const fn full(mut self) -> Self {
        self.is_full = true;
        self
    }

    #[must_use]
    pub const fn foreign_keys(mut self) -> Self {
        self.has_foreign_keys = true;
        self
    }

    #[must_use]
    pub const fn initialize(mut self, initialize: fn(&Connection) -> Step<()>) -> Self {
        self.initialize = Some(initialize);
        self
    }

    fn open(&self, notes: &mut Notes) -> Step<Connection> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(|error| {
                HermesError::os(&error).with("filename", folder.to_string_lossy())
            })?;
        }
        let base = Connection::open(&self.path)?;
        base.busy_timeout(self.wait)?;
        self.choose_journal(&base, notes)?;
        if self.has_foreign_keys {
            base.pragma_update(None, "foreign_keys", true)?;
        }
        if self.is_full {
            base.pragma_update(None, "synchronous", "FULL")?;
        }
        if let Some(initialize) = self.initialize {
            initialize(&base)?;
        }
        Ok(base)
    }

    /// Does the work with an open database, and closes it.
    pub async fn with<T: Send + 'static>(
        &self,
        near: &Live<'_>,
        work: impl FnOnce(&mut Connection) -> Step<T> + Send + 'static,
    ) -> Done<T> {
        let database = self.clone();
        let (done, notes) = blocking(move || {
            let mut notes = Notes::new();
            let done = database
                .open(&mut notes)
                .and_then(|mut base| work(&mut base));
            (done, notes)
        })
        .await?;
        for (level, text) in notes {
            log_to(near, "sqlite_support", level, &text).await?;
        }
        Ok(done?)
    }

    /// The same in one transaction that is the only writer from its start on. An error takes all of its steps back.
    pub async fn transaction<T: Send + 'static>(
        &self,
        near: &Live<'_>,
        work: impl FnOnce(&Connection) -> Step<T> + Send + 'static,
    ) -> Done<T> {
        self.with(near, |base| {
            let transaction = base.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let done = work(&transaction)?;
            transaction.commit()?;
            Ok(done)
        })
        .await
    }

    /// `apply_wal_with_fallback(connection)`.
    fn choose_journal(&self, base: &Connection, notes: &mut Notes) -> Step<()> {
        let label = self.label;
        let current = mode_on_disk(base);
        let file = base
            .path()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let is_in = |kinds: &[&str]| {
            let folder = file.as_deref().and_then(Path::parent);
            folder.is_some_and(|folder| is_on(folder, kinds))
        };
        let shown = file
            .as_deref()
            .map(|file| file.to_string_lossy().into_owned());
        let shown = shown.as_deref().unwrap_or(label);
        if current.as_deref() == Some("wal") {
            if self.wants_delete {
                note(notes, Note::DeleteOverridden, label, DELETE_OVERRIDDEN);
            }
            if is_in(&CROSS_VM) {
                note(notes, Note::CrossVmWal, shown, CROSS_VM_WAL);
            }
            if is_in(&NETWORK) {
                note(notes, Note::NetworkWal, shown, NETWORK_WAL);
            }
            limit_wal(base);
            return Ok(());
        }
        if self.wants_delete {
            if current.is_none() {
                return Err(operational(CANNOT_VERIFY_DELETE).into());
            }
            let actual = set_mode_now(base, "DELETE")?;
            if actual == "delete" {
                return Ok(());
            }
            let actual = if actual.is_empty() {
                "no result"
            } else {
                &actual
            };
            let text = format!("could not set configured journal_mode=delete (got {actual})");
            return Err(operational(text).into());
        }
        let Some(current) = current else {
            note(notes, Note::Unknown, label, UNKNOWN_MODE);
            return Ok(());
        };
        if is_in(&CROSS_VM) {
            note(notes, Note::CrossVm, label, CROSS_VM_NEW);
            set_mode_now(base, "DELETE")?;
            return Ok(());
        }
        if is_in(&NETWORK) && !self.is_chosen {
            note(notes, Note::NetworkNew, shown, NETWORK_NEW);
            return Ok(());
        }
        self.enable_wal(base, &current, notes)
    }

    fn enable_wal(&self, base: &Connection, before: &str, notes: &mut Notes) -> Step<()> {
        let label = self.label;
        let is_upgrade = page_count(base) > 0;
        let error = match set_mode_with_retry(base) {
            Ok(mode) if mode == "wal" => {
                if is_upgrade {
                    let text = format!(
                        "on-disk journal_mode was {before} and has been switched to WAL. This rewrites the database \
                         header and persists after this process exits. If {before} was a deliberate choice (for \
                         example the mitigation for the SQLite WAL-reset bug, or a WAL-unsafe filesystem), setting it \
                         with PRAGMA on the file will not survive -- every open re-applies the configured mode. Set \
                         `database.journal_mode: delete` in config.yaml to make it stick."
                    );
                    note(notes, Note::Upgraded, label, &text);
                }
                limit_wal(base);
                return Ok(());
            }
            Ok(mode) => {
                let mode = ferrmes_base::python::quoted(&mode);
                let text = format!("journal_mode=WAL refused without raising (still {mode})");
                note(notes, Note::Fallback, label, &fallback(&text));
                return Ok(());
            }
            Err(error) => error,
        };
        let text = database_error(&error).text();
        let is_known = ["locking protocol", "not authorized", "disk i/o error"]
            .iter()
            .any(|known| text.to_lowercase().contains(known));
        if !is_known || matches!(mode_on_disk(base).as_deref(), Some("wal") | None) {
            return Err(error.into());
        }
        note(notes, Note::Fallback, label, &fallback(&text));
        if let Err(second) = set_mode_now(base, "DELETE") {
            let second = database_error(&second).text();
            let text = format!(
                "both WAL and DELETE journal_mode failed (WAL: {text}; DELETE: {second}) — continuing with the \
                 connection's current journal mode (reads/writes still work). Typically seen on APFS external SSDs \
                 under heavy contention."
            );
            note(notes, Note::BothFailed, label, &text);
        }
        Ok(())
    }
}

/// Whether the settings of the profile name a journal mode. Settings that nobody can read count as a choice.
async fn is_mode_chosen(near: &Live<'_>) -> Done<bool> {
    let Some(settings) = near
        .other("hermes_cli.config:read_raw_config_readonly")
        .make("", ())
        .await?
    else {
        return Ok(false);
    };
    if settings
        .is_one_of(&["hermes_cli.config_read_errors:FailedConfigRead"])
        .await?
    {
        return Ok(true);
    }
    let Plain(settings) = settings.field("").await?;
    Ok(settings["database"]["journal_mode"].is_string())
}

/// The journal mode in the file. `None` means that nobody can say it now.
fn mode_on_disk(base: &Connection) -> Option<String> {
    for _ in 0..4 {
        match base.query_row("PRAGMA journal_mode", (), |row| row.get::<_, String>(0)) {
            Ok(mode) => return Some(mode.trim().to_lowercase()),
            Err(error) if is_io_error(&error) => thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
    None
}

fn is_io_error(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::SystemIoFailure)
}

fn set_mode(base: &Connection, mode: &str) -> rusqlite::Result<String> {
    base.query_row(&format!("PRAGMA journal_mode={mode}"), (), |row| {
        Ok(row.get::<_, String>(0)?.trim().to_lowercase())
    })
}

fn set_mode_with_retry(base: &Connection) -> rusqlite::Result<String> {
    let mut mode = set_mode(base, "WAL");
    for _ in 0..2 {
        if !mode.as_ref().is_err_and(is_io_error) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
        mode = set_mode(base, "WAL");
    }
    mode
}

/// Changes the mode only when nobody else uses the file now.
fn set_mode_now(base: &Connection, mode: &str) -> rusqlite::Result<String> {
    let wait: i64 = base.query_row("PRAGMA busy_timeout", (), |row| row.get(0))?;
    base.busy_timeout(Duration::ZERO)?;
    let set = set_mode(base, mode);
    base.busy_timeout(Duration::from_millis(u64::try_from(wait).unwrap_or(0)))?;
    set
}

fn page_count(base: &Connection) -> i64 {
    base.query_row("PRAGMA page_count", (), |row| row.get(0))
        .unwrap_or(0)
}

fn limit_wal(base: &Connection) {
    let set = base.query_row(
        &format!("PRAGMA journal_size_limit={WAL_SIZE_LIMIT}"),
        (),
        |_| Ok(()),
    );
    if let Err(error) = set {
        tracing::debug!("journal_size_limit not applied: {error}");
    }
}

/// Whether a folder is on one of these file systems.
fn is_on(folder: &Path, kinds: &[&str]) -> bool {
    let folder = files::resolve(folder);
    let Ok(mounts) = fs::read("/proc/self/mountinfo") else {
        return false;
    };
    let mounts = String::from_utf8_lossy(&mounts);
    let kind = mounts
        .lines()
        .filter_map(|line| {
            let (fields, rest) = line.split_once(" - ")?;
            let place = unescaped(fields.split_whitespace().nth(4)?);
            let kind = rest.split_whitespace().next()?;
            folder.starts_with(&place).then_some((place.len(), kind))
        })
        // The last one of two with the same place is on top.
        .max_by_key(|(length, _)| *length);
    kind.is_some_and(|(_, kind)| kinds.contains(&kind.to_lowercase().as_str()))
}

/// The table of the mounts has a space as `\040`.
fn unescaped(place: &str) -> String {
    [
        ("\\040", " "),
        ("\\011", "\t"),
        ("\\012", "\n"),
        ("\\134", "\\"),
    ]
    .iter()
    .fold(place.to_owned(), |place, (code, letter)| {
        place.replace(code, letter)
    })
}

/// `add_column_if_missing(connection, table, column, definition)`.
pub fn add_column(base: &Connection, table: &str, definition: &str) -> rusqlite::Result<bool> {
    match base.execute(&format!("ALTER TABLE {table} ADD COLUMN {definition}"), ()) {
        Ok(_) => Ok(true),
        Err(rusqlite::Error::SqliteFailure(_, Some(text)))
            if text.to_lowercase().contains("duplicate column name") =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// A row as `dict(row)`.
pub fn record(row: &Row<'_>) -> rusqlite::Result<Map<String, Value>> {
    let names = row.as_ref().column_names();
    let mut record = Map::new();
    for (index, name) in names.into_iter().enumerate() {
        record.insert(name.to_owned(), cell(row.get_ref(index)?));
    }
    Ok(record)
}

fn cell(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
        ValueRef::Blob(bytes) => json!({"$bytes": bytes}),
    }
}

/// A JSON value for a `?` of a statement.
pub fn bound(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::Bool(value) => Cell::Integer(i64::from(*value)),
        Value::Number(number) => number.as_i64().map_or_else(
            || Cell::Real(number.as_f64().unwrap_or_default()),
            Cell::Integer,
        ),
        Value::String(text) => Cell::Text(text.clone()),
        other => Cell::Text(other.to_string()),
    }
}

/// The first row, or `None`.
pub fn first(
    base: &Connection,
    statement: &str,
    params: impl Params,
) -> rusqlite::Result<Option<Map<String, Value>>> {
    base.query_row(statement, params, record).optional()
}

/// All rows.
pub fn all(
    base: &Connection,
    statement: &str,
    params: impl Params,
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let mut statement = base.prepare(statement)?;
    let rows = statement.query_map(params, record)?;
    rows.collect()
}

/// Whether something is true for Python.
pub async fn truth(near: &Live<'_>, name: &str, args: Value) -> Done<bool> {
    let Truth(is_true) = ask(near, name, args).await?;
    Ok(is_true)
}

fn fallback(reason: &str) -> String {
    format!(
        "WAL journal_mode unsupported on this filesystem ({reason}) — falling back to journal_mode=DELETE (slower \
         rollback-journal mode; reduces concurrency but works on NFS/SMB/FUSE/ZFS). See \
         https://www.sqlite.org/wal.html for details."
    )
}

const CANNOT_VERIFY_DELETE: &str = "could not verify journal mode before applying configured journal_mode=delete \
     (database is locked — possible concurrent openers); refusing to downgrade a database this process does not \
     exclusively own";
const DELETE_OVERRIDDEN: &str = "database.journal_mode=delete is configured but the on-disk database is already WAL; \
     keeping WAL (a live downgrade under open connections can corrupt the DB). To apply journal_mode=DELETE, stop \
     every Hermes process using this database and run `hermes sessions set-journal-mode delete` (add `--db PATH` for \
     a store other than state.db).";
const UNKNOWN_MODE: &str = "could not verify the on-disk journal mode (database is locked / busy); not issuing a \
     journal-mode set-pragma while another connection may hold the file (it could unlink the -wal/-shm sidecars that \
     connection still uses). Leaving the file untouched; this connection inherits the on-disk mode.";
const CROSS_VM_NEW: &str = "database directory is on a cross-VM filesystem (virtiofs/9p — typical for Docker Desktop \
     / OrbStack / Podman host bind mounts). SQLite WAL shared-memory is not coherent across the VM boundary and can \
     silently corrupt the database, so journal_mode=DELETE is used instead. To restore WAL concurrency, move the \
     database onto a native volume (e.g. a named Docker volume) instead of a host bind mount.";
const CROSS_VM_WAL: &str = "existing WAL-mode database is on a cross-VM filesystem (virtiofs/9p — typical for Docker \
     Desktop / OrbStack / Podman host bind mounts). SQLite WAL shared-memory is not coherent across the VM boundary \
     and concurrent writers can silently corrupt the database. Hermes does not live-downgrade an on-disk WAL \
     database. Fix one of two ways: stop every Hermes process using this database and run `hermes sessions \
     set-journal-mode delete` (set `database.journal_mode: delete` in config.yaml to keep it), or move the database \
     onto a native volume (e.g. a named Docker volume).";
const NETWORK_WAL: &str = "existing WAL-mode database is on a network filesystem (nfs/cifs/smb/sshfs). Every WAL \
     shared-memory (-shm) lock is a network round trip there, so concurrent connections can stall for tens of \
     seconds, and concurrent writers risk silent corruption. Hermes does not live-downgrade an on-disk WAL database. \
     To switch it: stop every Hermes process using it, run `hermes sessions set-journal-mode delete` (add `--db PATH` \
     for a store other than state.db), and set `database.journal_mode: delete` in config.yaml; or move the database \
     onto local disk.";
const NETWORK_NEW: &str = "database is on a network filesystem (nfs/cifs/smb/sshfs); not enabling WAL because its \
     shared-memory locks are network round trips that stall concurrent connections. Using the rollback journal \
     (journal_mode=DELETE). Set `database.journal_mode: wal` in config.yaml to force WAL, or `database.journal_mode: \
     delete` to make this choice explicit.";
