//! The journal: where `SQLite` keeps a change until it is complete.
//!
//! With a write-ahead log, others can read while somebody writes. Each open file needs memory that all programs share
//! for it, and some disks cannot give that. The rules and the texts are those of `sqlite_support.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`). Hermes also has rules for a fault in `SQLite` before 3.51.3. The copy of `SQLite` in this
//! package does not have the fault.

mod disk;
mod once;
mod settings;

use std::{fmt, path::Path, thread, time::Duration};

use rusqlite::{Connection, ErrorCode, OptionalExtension, types::ValueRef};
use tracing::debug;

use crate::{
    DatabaseSettings, StoreError,
    error::{if_it_works, is_disk_error, is_operational, sqlite_message},
    hermes_format::LOG,
    options::ConfiguredJournal,
};

use disk::Disk;
use once::Once;
pub(crate) use settings::apply_settings;
#[cfg(test)]
pub(crate) use settings::set_synchronous;

/// Without a limit, the write-ahead log stays as large as the largest change ever was.
const LOG_SIZE_LIMIT: u32 = 64 * 1024 * 1024;
const PAUSE_AFTER_DISK_ERROR: Duration = Duration::from_millis(50);

/// What the file says about its journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JournalMode {
    WriteAheadLog,
    /// One of the other modes, as `SQLite` writes it. `delete` is the usual one.
    Other(String),
}

impl JournalMode {
    fn delete() -> Self {
        Self::Other("delete".to_owned())
    }

    fn new(mode: &str) -> Option<Self> {
        match mode.trim().to_lowercase() {
            mode if mode.is_empty() => None,
            mode if mode == "wal" => Some(Self::WriteAheadLog),
            mode => Some(Self::Other(mode)),
        }
    }
}

impl fmt::Display for JournalMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WriteAheadLog => "wal",
            Self::Other(mode) => mode,
        })
    }
}

/// Runs a `PRAGMA`. The tests have a connection to a disk that fails.
trait Pragmas {
    /// Returns the first value, or nothing if there is none.
    fn run(&self, statement: &str) -> rusqlite::Result<Option<String>>;
}

impl Pragmas for Connection {
    fn run(&self, statement: &str) -> rusqlite::Result<Option<String>> {
        let value = self.query_row(statement, [], |row| {
            Ok(match row.get_ref(0)? {
                ValueRef::Integer(number) => Some(number.to_string()),
                value => value.as_str_or_null()?.map(str::to_owned),
            })
        });
        Ok(value.optional()?.flatten())
    }
}

/// Gives the file the journal that Hermes gives it, and returns the mode of the file. When another program holds the
/// file, nobody knows its mode. Then nothing changes, and the answer is the usual mode.
pub(crate) fn choose(
    conn: &Connection,
    label: &str,
    settings: &DatabaseSettings,
) -> Result<JournalMode, StoreError> {
    let file = conn.path().unwrap_or_default();
    let choice = Choice {
        conn,
        label,
        file,
        disk: Disk::of(file.as_ref()),
        configured: settings.journal,
    };
    choice.make()
}

/// Whether the file is in a folder of the computer around a virtual machine.
pub(crate) fn is_shared_with_host(file: &Path) -> bool {
    Disk::of(file) == Disk::SharedWithHost
}

/// The mode in the header of the file, or `None` if nobody can read it now. A damaged file gives an error.
pub(crate) fn present_mode(conn: &Connection) -> rusqlite::Result<Option<JournalMode>> {
    read_mode(conn)
}

fn read_mode(conn: &impl Pragmas) -> rusqlite::Result<Option<JournalMode>> {
    const READS: usize = 4;
    let mut last_error = None;
    for _ in 0..READS {
        match conn.run("PRAGMA journal_mode") {
            Ok(mode) => return Ok(mode.and_then(|mode| JournalMode::new(&mode))),
            Err(error) if is_disk_error(&error) => last_error = Some(error),
            Err(error) if is_operational(&error) => return Ok(None),
            Err(error) => return Err(error),
        }
        thread::sleep(PAUSE_AFTER_DISK_ERROR);
    }
    let error = last_error.as_ref().map_or_else(String::new, sqlite_message);
    debug!(target: LOG, "_on_disk_journal_mode: retries exhausted on disk read ({error})");
    Ok(None)
}

/// The disk cannot have a write-ahead log.
fn is_refusal_of_disk(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::FileLockingProtocolFailed | ErrorCode::SystemIoFailure)
    )
}

struct Choice<'a, P> {
    conn: &'a P,
    /// The name of the database in the log.
    label: &'a str,
    file: &'a str,
    disk: Disk,
    configured: ConfiguredJournal,
}

impl<P: Pragmas> Choice<'_, P> {
    fn make(&self) -> Result<JournalMode, StoreError> {
        let present = read_mode(self.conn)?;
        if present == Some(JournalMode::WriteAheadLog) {
            // Others can have the file open. A change of the mode would destroy what they wrote into the log.
            self.log_kept_log();
            self.set_limits()?;
            return Ok(JournalMode::WriteAheadLog);
        }
        if self.configured == ConfiguredJournal::Delete {
            if present.is_none() {
                return Err(StoreError::JournalUnknown);
            }
            return match self.set_without_waiting("DELETE")? {
                Some(JournalMode::Other(mode)) if mode == "delete" => Ok(JournalMode::delete()),
                mode => Err(StoreError::JournalNotSet(
                    mode.map_or_else(|| "no result".to_owned(), |mode| mode.to_string()),
                )),
            };
        }
        let Some(present) = present else {
            Once::ModeUnknown.log(self.label);
            return Ok(JournalMode::WriteAheadLog);
        };
        match self.disk {
            Disk::SharedWithHost => {
                Once::SharedDisk.log(self.label);
                let mode = self.set_without_waiting("DELETE")?;
                Ok(mode.unwrap_or_else(JournalMode::delete))
            }
            Disk::Network if self.configured == ConfiguredJournal::Unset => {
                Once::NetworkDisk.log(self.file);
                Ok(present)
            }
            Disk::Network | Disk::Local => self.enable_log(&present),
        }
    }

    fn log_kept_log(&self) {
        if self.configured == ConfiguredJournal::Delete {
            Once::DeleteNotUsed.log(self.label);
        }
        match self.disk {
            Disk::SharedWithHost => Once::LogOnSharedDisk.log(self.file),
            Disk::Network => Once::LogOnNetworkDisk.log(self.file),
            Disk::Local => {}
        }
    }

    fn enable_log(&self, present: &JournalMode) -> Result<JournalMode, StoreError> {
        // Somebody can have chosen the mode of a file with content.
        let is_change = self.has_content();
        let enabled = || {
            if is_change {
                Once::Changed(present).log(self.label);
            }
            self.set_limits()?;
            Ok(JournalMode::WriteAheadLog)
        };
        let set = || self.mode_after("PRAGMA journal_mode=WAL");
        let mut error = match set() {
            Ok(Some(JournalMode::WriteAheadLog)) => return enabled(),
            Ok(mode) => {
                // Some network disks refuse without an error.
                let still = mode.as_ref().map_or_else(String::new, ToString::to_string);
                let reason = format!("journal_mode=WAL refused without raising (still '{still}')");
                Once::LogRefused(&reason).log(self.label);
                return Ok(mode.unwrap_or_else(JournalMode::delete));
            }
            Err(error) if !is_refusal_of_disk(&error) => return Err(error.into()),
            Err(error) => error,
        };
        // The disk can have a short fault, and then a change of the mode would be wrong.
        for _ in 0..2 {
            if !is_disk_error(&error) {
                break;
            }
            thread::sleep(PAUSE_AFTER_DISK_ERROR);
            match set() {
                Ok(Some(JournalMode::WriteAheadLog)) => return enabled(),
                Ok(_) => break,
                Err(other) if !is_disk_error(&other) => return Err(other.into()),
                Err(same) => error = same,
            }
        }
        if matches!(
            read_mode(self.conn)?,
            None | Some(JournalMode::WriteAheadLog)
        ) {
            return Err(error.into());
        }
        let reason = sqlite_message(&error);
        Once::LogRefused(&reason).log(self.label);
        match self.set_mode_without_waiting("DELETE") {
            Ok(_) => Ok(JournalMode::delete()),
            Err(error) if is_operational(&error) => {
                let of_delete = sqlite_message(&error);
                Once::BothRefused(&reason, &of_delete).log(self.label);
                let mode = if_it_works(self.mode_after("PRAGMA journal_mode"))?.flatten();
                Ok(mode.unwrap_or_else(JournalMode::delete))
            }
            Err(error) => Err(error.into()),
        }
    }

    fn mode_after(&self, statement: &str) -> rusqlite::Result<Option<JournalMode>> {
        let mode = self.conn.run(statement)?;
        Ok(mode.and_then(|mode| JournalMode::new(&mode)))
    }

    fn set_without_waiting(&self, mode: &str) -> Result<Option<JournalMode>, StoreError> {
        Ok(self.set_mode_without_waiting(mode)?)
    }

    /// Fails at once if another program has the file open. To wait would put the change between two writes of the other
    /// program.
    fn set_mode_without_waiting(&self, mode: &str) -> rusqlite::Result<Option<JournalMode>> {
        let wait = if_it_works(self.conn.run("PRAGMA busy_timeout"))?.flatten();
        let wait = wait.unwrap_or_else(|| "0".to_owned());
        self.conn.run("PRAGMA busy_timeout=0")?;
        let result = self.mode_after(&format!("PRAGMA journal_mode={mode}"));
        if_it_works(self.conn.run(&format!("PRAGMA busy_timeout={wait}")))?;
        result
    }

    /// A new file has no pages.
    fn has_content(&self) -> bool {
        let pages = self.conn.run("PRAGMA page_count").ok().flatten();
        pages.is_some_and(|pages| pages.parse::<i64>().is_ok_and(|pages| pages > 0))
    }

    /// The settings that belong to each write-ahead log.
    fn set_limits(&self) -> rusqlite::Result<()> {
        let limit = format!("PRAGMA journal_size_limit={LOG_SIZE_LIMIT}");
        let limited = self.conn.run(&limit).inspect_err(|error| {
            if is_operational(error) {
                let error = sqlite_message(error);
                debug!(target: LOG, "journal_size_limit not applied: {error}");
            }
        });
        if_it_works(limited)?;
        // Apple does not promise that data is on the disk after a usual `fsync`.
        #[cfg(target_os = "macos")]
        for statement in ["PRAGMA checkpoint_fullfsync=1", "PRAGMA synchronous=FULL"] {
            if_it_works(self.conn.run(statement))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::HashMap, env};

    use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
    use rusqlite::ffi;
    use serde::Deserialize;
    use serde_json::{Value, json};

    use crate::testing::{Log, answers_of_hermes, shown_error, this_program};

    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        disk: String,
        configured: Option<String>,
        answers: HashMap<String, Vec<Answer>>,
    }

    #[derive(Clone, Deserialize)]
    #[serde(untagged)]
    enum Answer {
        Error { error: (String, i32) },
        Value(Value),
    }

    /// Gives the answers of the case to the statements, and an empty answer when none is left.
    struct PreparedConnection {
        answers: RefCell<HashMap<String, Vec<Answer>>>,
        statements: RefCell<Vec<String>>,
    }

    impl Pragmas for PreparedConnection {
        fn run(&self, statement: &str) -> rusqlite::Result<Option<String>> {
            self.statements.borrow_mut().push(statement.to_owned());
            let mut answers = self.answers.borrow_mut();
            let answers = answers.get_mut(statement).filter(|left| !left.is_empty());
            match answers.map(|answers| answers.remove(0)) {
                None | Some(Answer::Value(Value::Null)) => Ok(None),
                Some(Answer::Value(Value::String(text))) => Ok(Some(text)),
                Some(Answer::Value(value)) => Ok(Some(value.to_string())),
                Some(Answer::Error {
                    error: (text, code),
                }) => Err(rusqlite::Error::SqliteFailure(
                    ffi::Error::new(code),
                    Some(text),
                )),
            }
        }
    }

    fn answer(case: Case, log: &Log) -> Value {
        let lines_before = log.lines().len();
        let conn = PreparedConnection {
            answers: case.answers.into(),
            statements: RefCell::default(),
        };
        let choice = Choice {
            conn: &conn,
            label: &case.name,
            file: &format!("/disk/{}/state.db", case.name),
            disk: match case.disk.as_str() {
                "shared" => Disk::SharedWithHost,
                "network" => Disk::Network,
                _ => Disk::Local,
            },
            configured: match case.configured.as_deref() {
                None => ConfiguredJournal::Unset,
                Some("delete") => ConfiguredJournal::Delete,
                Some(_) => ConfiguredJournal::WriteAheadLog,
            },
        };
        let result = choice
            .make()
            .map_or_else(|error| shown_error(&error), |mode| mode.to_string().into());
        json!({
            "name": case.name,
            "result": result,
            "statements": conn.statements.into_inner(),
            "log": log.lines()[lines_before..],
        })
    }

    /// Hermes also has rules for the versions before 3.51.3, because these can lose a part of the log.
    #[test]
    fn the_copy_of_sqlite_does_not_have_the_known_fault() {
        assert!(rusqlite::version_number() >= 3_051_003);
    }

    #[test]
    fn each_disk_gets_the_journal_that_hermes_gives_it() {
        const IN_NEW_PROGRAM: &str = "FERRMES_JOURNAL_CASES";
        if env::var_os(IN_NEW_PROGRAM).is_none() {
            let test = "journal::tests::each_disk_gets_the_journal_that_hermes_gives_it";
            let done = this_program(test)
                .env(IN_NEW_PROGRAM, "1")
                .output()
                .unwrap();
            let output = String::from_utf8_lossy(&done.stdout);
            let errors = String::from_utf8_lossy(&done.stderr);
            assert!(output.contains("1 passed"), "{errors}{output}");
            return;
        }
        let log = Log::start();
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../tests/hermes/journal_cases.json")).unwrap();
        let answers = answers_of_hermes(
            "journal",
            include_str!("../../tests/hermes/journal_answers.json"),
            cases.iter().map(|case| case.name.as_str()),
        );
        let mut differences = Vec::new();
        for (case, of_hermes) in cases.into_iter().zip(&answers) {
            let of_rust = answer(case, &log);
            let strict = Config::new(CompareMode::Strict);
            if let Err(difference) = assert_json_matches_no_panic(&of_rust, of_hermes, strict) {
                let name = &of_hermes["name"];
                differences.push(format!(
                    "# {name} (left: Rust, right: Hermes)\n{difference}"
                ));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n\n"));
    }
}
