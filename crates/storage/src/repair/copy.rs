//! Copies a complete database from one connection to another.

use std::{
    io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rusqlite::{
    Connection,
    backup::{Backup, StepResult},
};

use crate::{error::sqlite_message, hermes_format::os_error};

use super::all_files;

#[derive(Debug)]
pub(super) enum Error {
    Sqlite(rusqlite::Error),
    File(String),
    TimeIsOver(Duration),
}

impl Error {
    pub(super) fn of_sqlite(&self) -> Option<&rusqlite::Error> {
        match self {
            Self::Sqlite(error) => Some(error),
            Self::File(_) | Self::TimeIsOver(_) => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => f.write_str(&sqlite_message(error)),
            Self::File(message) => f.write_str(message),
            Self::TimeIsOver(limit) => write!(
                f,
                "timed out copying SQLite repair snapshot after {:.0}s",
                limit.as_secs_f64()
            ),
        }
    }
}

/// `from_path` is the file of `from`: a large one gets more time. The copy is one transaction, so a copy that stops
/// changes nothing.
pub(super) fn copy(from_path: &Path, from: &Connection, to: &mut Connection) -> Result<(), Error> {
    copy_for(limit(from_path)?, from, to)
}

fn limit(from_path: &Path) -> Result<Duration, Error> {
    const SHORTEST: Duration = Duration::from_mins(2);
    const SLOWEST_BYTES_PER_SECOND: u32 = 10 * 1024 * 1024;

    let mut size = 0;
    for file in all_files(from_path) {
        match file.metadata() {
            Ok(metadata) => size += metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::File(os_error(&error, &[&file]))),
        }
    }
    Ok(SHORTEST.max(Duration::from_secs(size) / SLOWEST_BYTES_PER_SECOND))
}

fn copy_for(limit: Duration, from: &Connection, to: &mut Connection) -> Result<(), Error> {
    const PAGES: i32 = 256;
    const PAUSE: Duration = Duration::from_millis(100);

    let deadline = Instant::now() + limit;
    let backup = Backup::new(from, to)?;
    loop {
        let step = backup.step(PAGES)?;
        if Instant::now() >= deadline {
            return Err(Error::TimeIsOver(limit));
        }
        match step {
            StepResult::Done => return Ok(()),
            StepResult::More => {}
            _ => thread::sleep(PAUSE),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use crate::files::beside;

    use super::*;

    /// A database with one value and enough other pages for more than one step of the copy.
    fn database(path: &Path, value: &str) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
             CREATE TABLE a (value); INSERT INTO a VALUES ('{value}');
             CREATE TABLE filler (value); INSERT INTO filler VALUES (zeroblob(4000000));"
        ))
        .unwrap();
        conn
    }

    fn value(conn: &Connection) -> String {
        conn.query_one("SELECT value FROM a", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_copy_has_the_log_and_leaves_readers_alone() {
        let home = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| home.path().join(name));
        let (from, mut to_conn) = (database(&from, "new"), database(&to, "old"));
        let reader = Connection::open(&to).unwrap();
        reader.execute_batch("BEGIN").unwrap();
        assert_eq!(value(&reader), "old");
        copy(&home.path().join("from"), &from, &mut to_conn).unwrap();
        assert_eq!(value(&reader), "old");
        reader.execute_batch("COMMIT").unwrap();
        assert_eq!(value(&reader), "new");
    }

    #[test]
    fn a_copy_that_takes_too_long_changes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| home.path().join(name));
        let (from, mut to) = (database(&from, "new"), database(&to, "old"));
        let error = copy_for(Duration::ZERO, &from, &mut to).unwrap_err();
        assert_eq!(
            error.to_string(),
            "timed out copying SQLite repair snapshot after 0s"
        );
        assert_eq!(value(&to), "old");
    }

    #[test]
    fn a_single_step_also_checks_the_deadline() {
        let from = Connection::open_in_memory().unwrap();
        let mut to = Connection::open_in_memory().unwrap();
        assert!(matches!(
            copy_for(Duration::ZERO, &from, &mut to),
            Err(Error::TimeIsOver(_))
        ));
    }

    #[test]
    fn a_large_file_gets_more_time() {
        const MEGABYTE: u64 = 1024 * 1024;
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        assert_eq!(limit(&path).unwrap(), Duration::from_mins(2));
        // The files have no content on the disk.
        let make = |path: &Path, megabytes| {
            let file = File::create(path).unwrap();
            file.set_len(megabytes * MEGABYTE).unwrap();
        };
        make(&path, 1200);
        assert_eq!(limit(&path).unwrap(), Duration::from_mins(2));
        make(&beside(&path, "-wal"), 9);
        let budget = limit(&path).unwrap();
        assert_eq!(budget, Duration::from_millis(120_900));
        assert_eq!(
            Error::TimeIsOver(budget).to_string(),
            "timed out copying SQLite repair snapshot after 121s"
        );
        assert!(matches!(limit(&path.join("child")), Err(Error::File(_))));
        make(&beside(&path, "-wal"), 600);
        assert_eq!(limit(&path).unwrap(), Duration::from_mins(3));
    }
}
