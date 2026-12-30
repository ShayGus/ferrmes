//! The `sqlite3` program: only it can read rows from the pages of a file without a list of the tables.
//!
//! The rules and the texts are those of `_lost_and_found.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    env, fs,
    io::{self, Read as _, Seek as _, SeekFrom, Write as _},
    os::unix::process::ExitStatusExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};

use regex::Regex;
use rusqlite::Connection;
use rustix::fs::{Access, access};
use serde_json::{Value, json};
use tracing::warn;

use crate::hermes_format::show_path;

use super::super::{RecoveryError, Watch};

pub(super) const GUIDANCE: &str = "A last-resort page-level salvage is available when a `.recover`-capable `sqlite3` \
    command-line shell is installed: its `.recover` command can rebuild rows into lost_and_found tables even when the \
    table schemas are unreadable (this is a CLI-only feature, not part of Python's sqlite3 module, and some distro builds \
    lack it — the shell must include the sqlite_dbpage extension, as the official builds from sqlite.org do). Install \
    such a sqlite3 CLI (e.g. `brew install sqlite` or the precompiled sqlite-tools from sqlite.org) so it is on PATH, \
    then re-run with --allow-partial.";
const HEADER_LENGTH: usize = 100;
const PROBE_TIME: Duration = Duration::from_secs(30);
const RECOVER_TIME: Duration = Duration::from_hours(1);
const END_TIME: Duration = Duration::from_mins(1);
/// The program ends at its own time, and Ctrl-C and the time limit must be seen before.
const LOOK_AGAIN: Duration = Duration::from_millis(10);
const TAIL_BYTES: u64 = 65_536;
const TAIL_LETTERS: usize = 2_000;

type Version = [u32; 3];

/// Why there is no `sqlite3` that this can use.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NoShell {
    /// No program, or one that cannot read pages.
    Missing,
    /// An error of this version can lose rows of a file in use.
    Unsafe(String),
}

pub(super) fn find(watch: &Watch<'_>) -> Result<Result<PathBuf, NoShell>, RecoveryError> {
    let Some(shell) = on_path() else {
        return Ok(Err(NoShell::Missing));
    };
    if !can_recover(&shell, watch)? {
        return Ok(Err(NoShell::Missing));
    }
    match version_of(&shell, watch)? {
        Some(version) if can_lose_rows(version) => {
            let version = version.map(|part| part.to_string()).join(".");
            warn!(
                target: "hermes_cli.session_lost_and_found",
                "sqlite3 CLI {} reports version {version}, which still carries the WAL-reset opener bug; refusing to use it \
                 for salvage",
                show_path(&shell)
            );
            Ok(Err(NoShell::Unsafe(format!(
                "reports version {version}, which has salvage against a ferrmes database with the WAL-reset bug \
                 (https://sqlite.org/wal.html#walresetbug, fixed in 3.51.3+ / backports 3.50.7 / 3.44.6; the vulnerable \
                 fresh-opener can unlink a live WAL/SHM pair and split the database into two generations, losing \
                 acknowledged writes — #100368). Install a fixed sqlite3 CLI (3.51.3+, e.g. `brew install sqlite` or the \
                 precompiled sqlite-tools from sqlite.org)"
            ))))
        }
        // A version that nobody can read is no reason against the program.
        _ => Ok(Ok(shell)),
    }
}

fn on_path() -> Option<PathBuf> {
    let folders = env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    env::split_paths(&folders)
        .map(|folder| folder.join("sqlite3"))
        .find(|program| program.is_file() && access(program, Access::EXEC_OK).is_ok())
}

/// `SQLite` has the error from version 3.7.0 on.
fn can_lose_rows(version: Version) -> bool {
    let is_repaired = version >= [3, 51, 3]
        || ([3, 50, 7]..[3, 51, 0]).contains(&version)
        || ([3, 44, 6]..[3, 45, 0]).contains(&version);
    version >= [3, 7, 0] && !is_repaired
}

#[expect(
    clippy::unwrap_used,
    reason = "the pattern never changes, and a test uses it"
)]
static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([0-9]+)\.([0-9]+)\.([0-9]+)").unwrap());

fn version_in(text: &str) -> Option<Version> {
    let (_, parts) = VERSION.captures(text)?.extract();
    let [Ok(first), Ok(second), Ok(third)] = parts.map(str::parse) else {
        return None;
    };
    Some([first, second, third])
}

fn version_of(shell: &Path, watch: &Watch<'_>) -> Result<Option<Version>, RecoveryError> {
    let asked = run(Command::new(shell).arg("--version"), watch)?;
    Ok(asked
        .filter(|asked| asked.status.success())
        .and_then(|asked| version_in(&asked.output)))
}

/// Some systems have a `sqlite3` without this command.
fn can_recover(shell: &Path, watch: &Watch<'_>) -> Result<bool, RecoveryError> {
    let Ok(folder) = tempfile::Builder::new()
        .prefix("hermes-recover-probe-")
        .tempdir()
    else {
        return Ok(false);
    };
    let probe = folder.path().join("probe.db");
    let made = Connection::open(&probe)
        .and_then(|conn| conn.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (1)"));
    if made.is_err() {
        return Ok(false);
    }
    let asked = run(
        Command::new(shell)
            .arg("-readonly")
            .arg(&probe)
            .arg(".recover"),
        watch,
    )?;
    Ok(
        asked
            .is_some_and(|asked| asked.status.success() && !asked.errors.contains("sqlite_dbpage")),
    )
}

struct Ended {
    status: ExitStatus,
    output: String,
    errors: String,
}

/// `None` if the program does not start or does not end in time.
fn run(command: &mut Command, watch: &Watch<'_>) -> Result<Option<Ended>, RecoveryError> {
    let start = |command: &mut Command| {
        let (output, errors) = (tempfile::tempfile()?, tempfile::tempfile()?);
        let child = command
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(errors.try_clone()?)
            .spawn()?;
        io::Result::Ok((child, output, errors))
    };
    let Ok((mut child, mut output, mut errors)) = start(command) else {
        return Ok(None);
    };
    let Some(status) = wait(&mut child, PROBE_TIME, watch)? else {
        end(&mut child);
        return Ok(None);
    };
    let read = (tail_of(&mut output), tail_of(&mut errors));
    let (Ok(output), Ok(errors)) = read else {
        return Ok(None);
    };
    Ok(Some(Ended {
        status,
        output,
        errors,
    }))
}

fn wait(
    child: &mut Child,
    limit: Duration,
    watch: &Watch<'_>,
) -> Result<Option<ExitStatus>, RecoveryError> {
    let start = Instant::now();
    loop {
        if let Err(stopped) = watch.show(None) {
            end(child);
            return Err(stopped);
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Some(status)),
            Ok(None) if start.elapsed() < limit => thread::sleep(LOOK_AGAIN),
            _ => return Ok(None),
        }
    }
}

fn end(child: &mut Child) {
    child.kill().ok();
    child.wait().ok();
}

/// The end of what a program wrote.
fn tail_of(file: &mut fs::File) -> io::Result<String> {
    let length = file.seek(SeekFrom::End(0))?;
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let skipped = text.chars().count().saturating_sub(TAIL_LETTERS);
    Ok(text.chars().skip(skipped).collect())
}

/// Why the program did not make a file with rows.
#[derive(Debug, thiserror::Error)]
pub(super) enum ShellError {
    #[error("{0}")]
    NoRows(String),
    #[error(transparent)]
    Other(#[from] RecoveryError),
}

/// Writes all rows that the pages of `source` have into the new file `rows`, and gives the facts for the report.
///
/// `source` must be a private copy. If its header is damaged, the program refuses the file, although the pages behind it
/// are good. Then this fills the header with zeros, and the program finds the form of the file in its pages.
pub(super) fn recover(
    shell: &Path,
    source: &Path,
    rows: &Path,
    watch: &Watch<'_>,
) -> Result<Value, ShellError> {
    let mut tries = Vec::new();
    let mut report = json!({"binary": super::super::paths::text(shell)});
    let mut works = try_all(shell, source, rows, watch, &mut tries)?;
    let is_refused = |dump: &Try| dump.dump_errors.contains("not a database");
    if !works && tries.iter().any(is_refused) {
        fs::OpenOptions::new()
            .write(true)
            .open(source)
            .and_then(|mut file| file.write_all(&[0; HEADER_LENGTH]))
            .map_err(|error| file_error(source, error))?;
        report["header_zeroed"] = json!(true);
        works = try_all(shell, source, rows, watch, &mut tries)?;
    }
    if works {
        report["attempts"] = tries.iter().map(Try::report).collect();
        return Ok(report);
    }
    let tries: Vec<_> = tries.iter().map(Try::to_string).collect();
    Err(ShellError::NoRows(format!(
        "sqlite3 .recover did not produce a usable lost_and_found database: {}",
        tries.join("; ")
    )))
}

fn file_error(path: &Path, source: io::Error) -> RecoveryError {
    RecoveryError::File {
        path: path.to_owned(),
        source,
    }
}

/// One run of the command.
struct Try {
    command: &'static str,
    dump_code: i32,
    load_code: i32,
    dump_errors: String,
    load_errors: String,
    works: bool,
}

impl Try {
    fn report(&self) -> Value {
        json!({
            "command": self.command,
            "dump_returncode": self.dump_code,
            "load_returncode": self.load_code,
            "dump_stderr_tail": self.dump_errors,
            "load_stderr_tail": self.load_errors,
            "usable": self.works,
        })
    }
}

impl std::fmt::Display for Try {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let errors = if self.dump_errors.is_empty() {
            &self.load_errors
        } else {
            &self.dump_errors
        };
        let text = format!(
            "[{}] dump rc={} load rc={} {errors}",
            self.command, self.dump_code, self.load_code
        );
        f.write_str(text.trim())
    }
}

fn try_all(
    shell: &Path,
    source: &Path,
    rows: &Path,
    watch: &Watch<'_>,
    tries: &mut Vec<Try>,
) -> Result<bool, ShellError> {
    // The first one leaves deleted rows out, and an older program does not know it.
    for command in [".recover --ignore-freelist", ".recover"] {
        if rows.exists() {
            fs::remove_file(rows).map_err(|error| file_error(rows, error))?;
        }
        let done = try_one(shell, source, rows, command, watch)?;
        let works = done.works;
        tries.push(done);
        if works {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The errors of the program go into a file, because a pipe that nobody reads would stop it.
fn try_one(
    shell: &Path,
    source: &Path,
    rows: &Path,
    command: &'static str,
    watch: &Watch<'_>,
) -> Result<Try, ShellError> {
    let failed = |error| file_error(shell, error);
    let mut dump_errors = tempfile::tempfile().map_err(failed)?;
    let mut load_errors = tempfile::tempfile().map_err(failed)?;
    let mut dump = Command::new(shell)
        .arg("-readonly")
        .arg(source)
        .arg(command)
        .stdout(Stdio::piped())
        .stderr(dump_errors.try_clone().map_err(failed)?)
        .spawn()
        .map_err(failed)?;
    let sql = dump.stdout.take().map_or_else(Stdio::null, Stdio::from);
    let load = load_errors.try_clone().and_then(|errors| {
        Command::new(shell)
            .arg(rows)
            .stdin(sql)
            .stdout(Stdio::null())
            .stderr(errors)
            .spawn()
    });
    let mut load = match load {
        Ok(load) => load,
        Err(error) => {
            end(&mut dump);
            return Err(failed(error).into());
        }
    };
    let ended = wait(&mut load, RECOVER_TIME, watch).and_then(|loaded| {
        let dumped = loaded
            .map(|_| wait(&mut dump, END_TIME, watch))
            .transpose()?;
        Ok(loaded.zip(dumped.flatten()))
    });
    let ended = match ended {
        Ok(Some(ended)) => ended,
        unfinished => {
            end(&mut dump);
            end(&mut load);
            unfinished?;
            return Err(ShellError::NoRows(format!(
                "sqlite3 .recover timed out after {}s",
                RECOVER_TIME.as_secs()
            )));
        }
    };
    let (load_code, dump_code) = (code(ended.0), code(ended.1));
    Ok(Try {
        command,
        dump_code,
        load_code,
        dump_errors: tail_of(&mut dump_errors).map_err(failed)?,
        load_errors: tail_of(&mut load_errors).map_err(failed)?,
        works: has_table(rows),
    })
}

/// A signal is a negative code for Python.
fn code(status: ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| -signal))
        .unwrap_or_default()
}

fn has_table(path: &Path) -> bool {
    if fs::metadata(path).map_or(0, |file| file.len()) == 0 {
        return false;
    }
    Connection::open(path)
        .and_then(|conn| {
            conn.prepare("SELECT 1 FROM sqlite_master WHERE type='table' LIMIT 1")?
                .exists([])
        })
        .unwrap_or(false)
}
