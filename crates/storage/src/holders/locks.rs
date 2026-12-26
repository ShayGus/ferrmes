//! Tells the log which program holds the write lock when a write gave up. The error names only the victim.

use std::{path::Path, time::Duration};

use tracing::warn;

use crate::hermes_format::show_path;

/// Writes the line that Hermes writes in this case.
pub(crate) fn log_write_lock_holders(path: &Path, waited: Duration) {
    let line = write_lock_warning(path, waited);
    warn!(target: "hermes_state_lockowners", "{line}");
}

fn write_lock_warning(path: &Path, waited: Duration) -> String {
    let resolved = path.canonicalize();
    let path = resolved.as_deref().unwrap_or(path);
    let holders = holders::of(path);
    let seconds = waited.as_secs();
    let name = show_path(path.file_name().unwrap_or_default());
    let detail = if holders.is_empty() {
        "no write-class lock held at the deadline (the holder released just before it)".to_owned()
    } else {
        holders.join(" | ")
    };
    format!("state.db write lock unavailable for {seconds}s ({name}): {detail}")
}

/// Only Linux shows the locks of all programs.
#[cfg(not(target_os = "linux"))]
mod holders {
    use std::path::Path;

    pub(super) fn of(_path: &Path) -> Vec<String> {
        Vec::new()
    }
}

/// The crate `procfs` reads the same list, but it shows a program that waits for a lock as one that holds it.
#[cfg(target_os = "linux")]
mod holders {
    use std::{
        fs, io,
        os::unix::fs::MetadataExt,
        path::{Path, PathBuf},
    };

    use rustix::fs::makedev;

    use crate::hermes_format::{is_whitespace, show_path};

    use super::super::commands::command_line;

    const LOCKS: &str = "/proc/locks";
    /// The list changes while a program reads it, so one read can miss a lock.
    const READS: usize = 3;
    /// Where `SQLite` puts the locks of a file without a write-ahead log.
    const PENDING_BYTE: u64 = 0x4000_0000;

    /// A file of the database, and its numbers in the list of locks.
    struct DatabaseFile {
        path: PathBuf,
        suffix: &'static str,
        device: u64,
        inode: u64,
    }

    /// A lock that stops a writer.
    #[derive(Debug, PartialEq)]
    struct WriteLock<'a> {
        /// `None` if the system does not say whose lock it is.
        pid: Option<u32>,
        name: String,
        file: &'a Path,
    }

    /// One text for each lock that stops a writer of the database.
    pub(super) fn of(path: &Path) -> Vec<String> {
        let files = files(path);
        let lists: io::Result<Vec<_>> = (0..READS).map(|_| fs::read_to_string(LOCKS)).collect();
        let Ok(lists) = lists else {
            return Vec::new();
        };
        let locks = write_locks(&lists, &files);
        let texts = locks.iter().map(|lock| {
            let who = lock.pid.map_or_else(
                || "OFD lock, owner pid not exported by the kernel".to_owned(),
                |pid| format!("PID {pid} ({})", shown_program(pid)),
            );
            let file = show_path(lock.file.file_name().unwrap_or_default());
            format!("{who} holds {} lock on {file}", lock.name)
        });
        texts.collect()
    }

    /// The locks that are in one of the lists, each one time.
    fn write_locks<'a>(lists: &[String], files: &'a [DatabaseFile]) -> Vec<WriteLock<'a>> {
        let mut locks = Vec::new();
        let lines = lists.iter().flat_map(|list| list.lines());
        for lock in lines.filter_map(|line| write_lock(line, files)) {
            if !locks.contains(&lock) {
                locks.push(lock);
            }
        }
        locks
    }

    fn files(path: &Path) -> Vec<DatabaseFile> {
        let file = |suffix| {
            let mut file = path.as_os_str().to_owned();
            file.push(suffix);
            let metadata = fs::metadata(&file).ok()?;
            Some(DatabaseFile {
                path: file.into(),
                suffix,
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        };
        ["", "-wal", "-shm"].into_iter().filter_map(file).collect()
    }

    /// Reads `N: POSIX ADVISORY WRITE PID MAJOR:MINOR:INODE START END`. A program that waits has `->` after the number.
    fn write_lock<'a>(line: &str, files: &'a [DatabaseFile]) -> Option<WriteLock<'a>> {
        let mut fields = line.split_whitespace().skip(1);
        let (kind, _, access) = (fields.next()?, fields.next()?, fields.next()?);
        if kind == "->" || access != "WRITE" {
            return None;
        }
        let pid: i64 = fields.next()?.parse().ok()?;
        let mut numbers = fields.next()?.split(':');
        let mut device_number = || u32::from_str_radix(numbers.next()?, 16).ok();
        let device = makedev(device_number()?, device_number()?);
        let inode: u64 = numbers.next()?.parse().ok()?;
        let start = fields.next()?.parse().ok()?;
        let end = match fields.next()? {
            "EOF" => start,
            end => end.parse().ok()?,
        };
        let file = files
            .iter()
            .find(|file| (file.device, file.inode) == (device, inode))?;
        Some(WriteLock {
            pid: u32::try_from(pid).ok().filter(|pid| *pid > 0),
            name: name(file.suffix, start, end),
            file: &file.path,
        })
    }

    /// The meaning that `SQLite` gives to the bytes of a lock.
    fn name(suffix: &str, start: u64, end: u64) -> String {
        let name = match (suffix, start) {
            ("-shm", 120) if start == end => "WAL write",
            ("-shm", 121) if start == end => "WAL checkpoint",
            ("-shm", 122) if start == end => "WAL recover",
            ("-shm", 123..=127) if start == end => {
                return format!("WAL read slot {}", start - 123);
            }
            ("-shm", 128) if start == end => "shm dead-man switch",
            ("-shm", _) => return format!("shm bytes {start}-{end}"),
            (_, PENDING_BYTE) if start == end => "PENDING",
            (_, _) if start == PENDING_BYTE + 1 && start == end => "RESERVED",
            (_, _) if start == PENDING_BYTE + 2 => "SHARED range",
            _ => return format!("db bytes {start}-{end}"),
        };
        name.to_owned()
    }

    /// The first 80 characters of the command line, without the folder of the program.
    fn shown_program(pid: u32) -> String {
        command_line(pid).map_or_else(
            || "command line unavailable".to_owned(),
            |arguments| shown_command(&arguments),
        )
    }

    /// The name of the program without its folder, and the first of its arguments.
    fn shown_command(arguments: &[String]) -> String {
        let (program, arguments) = arguments
            .split_first()
            .map_or(("", [].as_slice()), |parts| {
                (parts.0.rsplit('/').next().unwrap_or(parts.0), parts.1)
            });
        let words: Vec<_> = [program]
            .into_iter()
            .chain(arguments.iter().map(String::as_str))
            .flat_map(|argument| argument.split(is_whitespace))
            .filter(|word| !word.is_empty())
            .collect();
        words.join(" ").chars().take(80).collect()
    }

    #[cfg(test)]
    mod tests {
        use std::{env, error::Error, os::unix::fs::symlink, process, time::Duration};

        use rusqlite::Connection;

        use super::*;

        #[test]
        fn the_program_that_writes_is_named() -> Result<(), Box<dyn Error>> {
            let home = tempfile::tempdir()?;
            let path = home.path().join("state.db");
            let conn = Connection::open(&path)?;
            conn.pragma_update(None, "journal_mode", "wal")?;
            assert_eq!(of(&path), Vec::<String>::new());
            conn.execute_batch("BEGIN IMMEDIATE")?;
            let mut arguments = env::args();
            let program = arguments.next().unwrap_or_default();
            let program = program.rsplit('/').next().unwrap_or_default().to_owned();
            let line: Vec<_> = [program].into_iter().chain(arguments).collect();
            let line: String = line.join(" ").chars().take(80).collect();
            let expected = format!(
                "PID {} ({line}) holds WAL write lock on state.db-shm",
                process::id()
            );
            assert_eq!(of(&path), [expected.as_str()]);
            let alias = home.path().join("alias.db");
            symlink(&path, &alias)?;
            assert_eq!(
                super::super::write_lock_warning(&alias, Duration::from_secs(20)),
                format!("state.db write lock unavailable for 20s (state.db): {expected}")
            );
            Ok(())
        }

        #[test]
        fn command_line_matches_hermes_holder_description() {
            let arguments = ["/bin/one\x1ctwo", "a\x1db\x1ec\x1fd", "  ", "\u{3000}e"];
            let arguments = arguments.map(str::to_owned);
            assert_eq!(shown_command(&arguments), "one two a b c d e");
            let long = ["hermes".to_owned(), "x".repeat(100)];
            assert_eq!(shown_command(&long), format!("hermes {}", "x".repeat(73)));
        }

        /// The names come from `parse_proc_locks` of Hermes.
        #[test]
        fn only_a_lock_that_stops_a_writer_counts() {
            let file = |suffix, inode| DatabaseFile {
                path: format!("/home/state.db{suffix}").into(),
                suffix,
                device: makedev(0x103, 0x2a),
                inode,
            };
            let files = [file("", 7), file("-wal", 8), file("-shm", 9)];
            for (line, expected) in [
                ("POSIX ADVISORY WRITE 5 103:2a:9 120 120", Some("WAL write")),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:9 121 121",
                    Some("WAL checkpoint"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:9 122 122",
                    Some("WAL recover"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:9 124 124",
                    Some("WAL read slot 1"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:9 128 128",
                    Some("shm dead-man switch"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:9 120 127",
                    Some("shm bytes 120-127"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:7 1073741824 1073741824",
                    Some("PENDING"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:7 1073741825 1073741825",
                    Some("RESERVED"),
                ),
                (
                    "POSIX ADVISORY WRITE 5 103:2a:7 1073741826 1073742335",
                    Some("SHARED range"),
                ),
                (
                    "FLOCK ADVISORY WRITE 5 103:2a:7 0 EOF",
                    Some("db bytes 0-0"),
                ),
                ("POSIX ADVISORY WRITE 5 103:2a:8 3 4", Some("db bytes 3-4")),
                ("POSIX ADVISORY READ 5 103:2a:9 120 120", None),
                ("-> POSIX ADVISORY WRITE 5 103:2a:9 120 120", None),
                ("POSIX ADVISORY WRITE 5 103:2a:10 120 120", None),
                ("POSIX ADVISORY WRITE 5 103:2b:9 120 120", None),
                ("POSIX ADVISORY WRITE", None),
            ] {
                let lock = write_lock(&format!("1: {line}"), &files);
                assert_eq!(
                    lock.as_ref().map(|lock| lock.name.as_str()),
                    expected,
                    "{line}"
                );
                assert!(lock.is_none_or(|lock| lock.pid == Some(5)));
            }
            let locked = "1: POSIX ADVISORY WRITE 5 103:2a:9 120 120\n".to_owned();
            for lists in [
                [String::new(), locked.clone(), String::new()],
                [locked.clone(), locked.clone(), locked],
            ] {
                assert_eq!(write_locks(&lists, &files).len(), 1);
            }
            let nobody = write_lock("1: OFDLCK ADVISORY WRITE -1 103:2a:9 120 120", &files);
            assert_eq!(nobody.map(|lock| lock.pid), Some(None));
        }
    }
}
