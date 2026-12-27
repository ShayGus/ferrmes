//! Whether a database works: its pages, its tables and its search indexes.

use std::{
    fs::{self, DirBuilder},
    io::Write,
    iter,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use chrono::Utc;
use ferrmes_types::Timestamp;
use rusqlite::{Connection, ErrorCode, ffi};

use crate::{
    error::{is_operational, sqlite_message},
    hermes_format::{abspath, os_error_with, path_text, repr::str_repr},
    search_index::{has_retired, remove_retired},
};

use super::{BUSY_TIMEOUT, connect, copy};

const INDEXES: [&str; 2] = ["messages_fts", "messages_fts_trigram"];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Health {
    Works,
    Damaged {
        reason: String,
        /// The disk did not take or give the data.
        is_disk_fault: bool,
    },
    /// The check itself did not work, and this is the reason.
    Unknown(String),
}

impl Health {
    fn damaged(step: &str, error: &rusqlite::Error) -> Self {
        let is_disk_fault = matches!(
            error.sqlite_error_code(),
            Some(
                ErrorCode::PermissionDenied
                    | ErrorCode::ReadOnly
                    | ErrorCode::SystemIoFailure
                    | ErrorCode::DiskFull
                    | ErrorCode::CannotOpen
            )
        );
        Self::Damaged {
            reason: format!("{step}{}", sqlite_message(error)),
            is_disk_fault,
        }
    }
}

/// Also writes a message for a test, because a damaged search index can still be read. The message does not stay: the
/// connection ends without a commit.
pub(crate) fn check(path: &Path) -> Health {
    let conn = match connect(path, BUSY_TIMEOUT) {
        Ok(conn) => conn,
        Err(error) => return Health::damaged("", &error),
    };
    let has_retired = conn
        .query_row("PRAGMA journal_mode", [], |_| Ok(()))
        .and_then(|()| has_retired(&conn));
    match has_retired {
        Ok(true) => return check_copy(path, &conn),
        Ok(false) => {}
        Err(error) => return Health::damaged("", &error),
    }
    match check_reads(&conn) {
        Ok(Health::Works) => check_write(&conn),
        Ok(health) => health,
        Err(error) => Health::damaged("", &error),
    }
}

fn check_reads(conn: &Connection) -> rusqlite::Result<Health> {
    let problems = crate::startup_progress::during_check(|| {
        let mut check = conn.prepare("PRAGMA integrity_check")?;
        problems(check.query_map([], |row| row.get(0))?)
    })?;
    if let Some(reason) = problems {
        return Ok(Health::Damaged {
            reason,
            is_disk_fault: false,
        });
    }
    conn.query_row("SELECT COUNT(*) FROM sessions", [], |_| Ok(()))?;
    for index in INDEXES {
        let search = conn
            .prepare(&format!(
                "SELECT 1 FROM {index} WHERE {index} MATCH '\"\"' LIMIT 1"
            ))
            .and_then(|mut query| query.exists([]));
        if let Err(error) = search
            && !is_missing_part(&error)
        {
            let step = format!("fts5 read probe failed on {index}: ");
            return Ok(Health::damaged(&step, &error));
        }
    }
    Ok(Health::Works)
}

/// The first lines of the check that are not "ok". An error stops the check itself, for example a fault of the disk.
fn problems(
    lines: impl Iterator<Item = rusqlite::Result<String>>,
) -> rusqlite::Result<Option<String>> {
    const SHOWN: usize = 3;

    let mut lines = lines.collect::<rusqlite::Result<Vec<_>>>()?;
    lines.retain(|line| !line.eq_ignore_ascii_case("ok"));
    lines.truncate(SHOWN);
    Ok((!lines.is_empty()).then(|| lines.join("; ")))
}

/// Each index keeps new words in memory first. The last statements write them, as a commit does.
fn check_write(conn: &Connection) -> Health {
    let write = || {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let id = format!(
            "_hermes_fts_health_probe_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        );
        let now = Timestamp::now().as_secs_f64();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at) VALUES (?, '_health_probe', ?)",
            (&id, now),
        )?;
        conn.execute(
            "INSERT INTO messages (session_id, role, content, timestamp) VALUES (?, 'user', '_fts_health_probe', ?)",
            (&id, now),
        )?;
        for index in INDEXES {
            match conn.execute_batch(&format!("INSERT INTO {index}({index}) VALUES('flush')")) {
                Err(error) if !is_missing_part(&error) => return Err(error),
                _ => {}
            }
        }
        Ok(())
    };
    let written: rusqlite::Result<()> = write();
    match written {
        // A file without tables is new, and the open makes them.
        Err(error) if !is_missing_part(&error) => {
            Health::damaged("fts5 write probe failed: ", &error)
        }
        _ => Health::Works,
    }
}

/// The open makes the tables and columns that a new file does not have yet.
fn is_missing_part(error: &rusqlite::Error) -> bool {
    let message = sqlite_message(error).to_lowercase();
    is_operational(error)
        && (message.contains("no such table") || message.contains("no such column"))
}

/// The retired index stops each new message until the next open removes it. So this removes it from a copy, and checks
/// that one. A problem with the copy says nothing about the file.
fn check_copy(path: &Path, conn: &Connection) -> Health {
    let without_copy =
        |error: String| Health::Unknown(format!("could not make the probe copy ({error})"));
    let folder = match Folder::new() {
        Ok(folder) => folder,
        Err(error) => return without_copy(error),
    };
    let health = check_in(&folder, path, conn);
    match folder.remove() {
        Ok(()) => health,
        // A disk that fails here can have damaged the copy too.
        Err(error) => without_copy(error),
    }
}

fn check_in(folder: &Folder, path: &Path, conn: &Connection) -> Health {
    let copy_path = folder.0.join("state.db");
    let copy = connect(&copy_path, BUSY_TIMEOUT)
        .map_err(copy::Error::from)
        .and_then(|mut to| copy::copy(path, conn, &mut to))
        .and_then(|()| Ok(connect(&copy_path, BUSY_TIMEOUT)?));
    let copy = match copy {
        Ok(copy) => copy,
        Err(error) => return health_without_copy(&error),
    };
    let removed = remove_retired(&copy);
    drop(copy);
    health_of_copy(match removed {
        Ok(_) => check(&copy_path),
        Err(error) => Health::damaged("", &error),
    })
}

/// To make the copy, `SQLite` only reads the file. So damage is damage of the file, and each other error is one of the
/// copy.
fn health_without_copy(error: &copy::Error) -> Health {
    let code = error.of_sqlite().and_then(rusqlite::Error::sqlite_error);
    let is_damage = code.is_some_and(|code| {
        [ffi::SQLITE_CORRUPT, ffi::SQLITE_NOTADB].contains(&code.extended_code.get())
    });
    if is_damage {
        Health::Damaged {
            reason: error.to_string(),
            is_disk_fault: false,
        }
    } else {
        Health::Unknown(format!("could not make the probe copy ({error})"))
    }
}

fn health_of_copy(copy: Health) -> Health {
    match copy {
        Health::Damaged {
            reason,
            is_disk_fault: true,
        } => Health::Unknown(format!("the probe copy failed ({reason})")),
        health => health,
    }
}

/// A folder that goes away with this value. The one of `tempfile` hides the number of an error, and the log needs it.
struct Folder(PathBuf);

impl Folder {
    /// Only this user can read it.
    fn new() -> Result<Self, String> {
        let parent = PARENT.as_ref().map_err(Clone::clone)?;
        let random: String = iter::repeat_with(fastrand::alphanumeric).take(8).collect();
        let path = parent.join(format!("hermes-cjk-probe-{random}"));
        let created = DirBuilder::new().mode(0o700).create(&path);
        created.map_err(os_error_with(&[&path]))?;
        Ok(Self(path))
    }

    /// Deletes the folder and the files in it.
    fn remove(self) -> Result<(), String> {
        let folder = &self.0;
        for file in fs::read_dir(folder).map_err(os_error_with(&[folder]))? {
            let file = file.map_err(os_error_with(&[folder]))?.path();
            fs::remove_file(&file).map_err(os_error_with(&[&file]))?;
        }
        fs::remove_dir(folder).map_err(os_error_with(&[folder]))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The folder for temporary files. It stays the same as long as the program runs.
static PARENT: LazyLock<Result<PathBuf, String>> = LazyLock::new(|| {
    let of_user = ["TMPDIR", "TEMP", "TMP"].map(std::env::var_os);
    let of_user = of_user
        .into_iter()
        .flatten()
        .filter(|path| !path.is_empty());
    let of_system = ["/tmp", "/var/tmp", "/usr/tmp"].map(PathBuf::from);
    let folders = of_user.map(PathBuf::from).chain(of_system);
    let folders = folders.chain(std::env::current_dir());
    let folders: Vec<_> = folders.map(|path| abspath(&path)).collect();
    first_usable(&folders)
});

/// The first folder in which a new file works, as Python looks for it.
fn first_usable(folders: &[PathBuf]) -> Result<PathBuf, String> {
    let works = |folder: &&PathBuf| {
        tempfile::tempfile_in(folder).is_ok_and(|mut file| file.write_all(b"blat").is_ok())
    };
    if let Some(folder) = folders.iter().find(works) {
        return Ok(folder.clone());
    }
    let shown = folders.iter().map(|folder| str_repr(&path_text(folder)));
    Err(format!(
        "[Errno 2] No usable temporary directory found in [{}]",
        shown.collect::<Vec<_>>().join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: i32) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(ffi::Error::new(code), None)
    }

    /// The errors are those of `test_fts_cjk_retirement_concurrency.py` in Hermes: a full or a broken disk for temporary
    /// files.
    #[test]
    fn a_fault_of_the_copy_is_no_damage_of_the_file() {
        let unknown = |reason: &str| Health::Unknown(reason.to_owned());
        let damaged = |reason: &str| Health::Damaged {
            reason: reason.to_owned(),
            is_disk_fault: false,
        };
        for (code, text) in [
            (ffi::SQLITE_FULL, Some("database or disk is full")),
            (ffi::SQLITE_IOERR_WRITE, Some("disk I/O error")),
            (
                ffi::SQLITE_READONLY,
                Some("attempt to write a readonly database"),
            ),
            (ffi::SQLITE_CANTOPEN, Some("unable to open database file")),
            (ffi::SQLITE_CORRUPT, None),
            (ffi::SQLITE_NOTADB, None),
        ] {
            let without_copy =
                text.map(|text| unknown(&format!("could not make the probe copy ({text})")));
            assert_eq!(
                health_without_copy(&error(code).into()),
                without_copy.unwrap_or_else(|| damaged(&sqlite_message(&error(code)))),
            );
            let of_copy =
                text.map(|text| unknown(&format!("the probe copy failed (a step: {text})")));
            assert_eq!(
                health_of_copy(Health::damaged("a step: ", &error(code))),
                of_copy.unwrap_or_else(|| damaged(&format!(
                    "a step: {}",
                    sqlite_message(&error(code))
                ))),
            );
        }
        assert_eq!(
            health_without_copy(&copy::Error::File("no space".to_owned())),
            unknown("could not make the probe copy (no space)")
        );
        assert_eq!(health_of_copy(damaged("x")), damaged("x"));
        assert_eq!(health_of_copy(Health::Works), Health::Works);
    }

    #[test]
    fn a_check_that_stops_is_no_line_of_the_check() {
        let line = |line: &str| Ok(line.to_owned());
        assert_eq!(problems([line("ok")].into_iter()), Ok(None));
        assert_eq!(
            problems(
                [
                    line("OK"),
                    line("row 1 missing"),
                    line("2"),
                    line("3"),
                    line("4")
                ]
                .into_iter()
            ),
            Ok(Some("row 1 missing; 2; 3".to_owned()))
        );
        let fault = || error(ffi::SQLITE_IOERR_READ);
        let end = problems([line("row 1 missing"), Err(fault())].into_iter());
        assert_eq!(end, Err(fault()));
        assert_eq!(
            health_of_copy(Health::damaged("", &end.unwrap_err())),
            Health::Unknown("the probe copy failed (disk I/O error)".to_owned()),
        );
    }

    /// Without the copy, the same errors are damage.
    #[test]
    fn a_fault_of_the_disk_under_the_file_is_damage() {
        let health = Health::damaged("", &error(ffi::SQLITE_IOERR));
        assert!(
            matches!(health, Health::Damaged { reason, is_disk_fault: true } if reason == "disk I/O error")
        );
        let health = Health::damaged("", &error(ffi::SQLITE_ERROR));
        assert!(matches!(
            health,
            Health::Damaged {
                is_disk_fault: false,
                ..
            }
        ));
    }

    #[test]
    fn a_folder_that_does_not_work_is_not_for_temporary_files() {
        let home = tempfile::tempdir().unwrap();
        let [missing, file, usable] =
            ["missing", "file", "usable"].map(|name| home.path().join(name));
        fs::write(&file, "").unwrap();
        fs::create_dir(&usable).unwrap();
        let folders = vec![
            missing.clone(),
            file,
            usable.clone(),
            home.path().to_owned(),
        ];
        assert_eq!(first_usable(&folders), Ok(usable));
        assert_eq!(
            first_usable(&[missing.clone(), "/dev/null".into()]),
            Err(format!(
                "[Errno 2] No usable temporary directory found in ['{}', '/dev/null']",
                missing.display()
            ))
        );
    }

    /// A folder in it stands for a file that nobody can delete.
    #[test]
    fn a_folder_that_stays_is_an_error() {
        let folder = Folder::new().unwrap();
        let path = folder.0.clone();
        fs::write(path.join("state.db"), "").unwrap();
        fs::create_dir(path.join("inner")).unwrap();
        let error = folder.remove().unwrap_err();
        let shown = path.join("inner");
        let reason = if cfg!(target_os = "macos") {
            "[Errno 1] Operation not permitted"
        } else {
            "directory"
        };
        assert!(
            error.ends_with(&format!("{reason}: '{}'", shown.display())),
            "{error}"
        );
        assert!(!path.exists());

        let folder = Folder::new().unwrap();
        let path = folder.0.clone();
        fs::write(path.join("state.db"), "").unwrap();
        folder.remove().unwrap();
        assert!(!path.exists());
    }
}
