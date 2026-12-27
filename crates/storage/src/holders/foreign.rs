//! Which programs have the database open.
//!
//! `SQLite` cannot say it. So this looks at the open files of each program, and only Linux and macOS show them. The rules
//! are those of `holders.py` and `dbfile.py` of Hermes.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, target_os = "macos"))]
mod scan;

use std::{ffi::OsString, fmt, path::Path};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::{io, path::PathBuf};

use crate::hermes_format::{path_text, repr::str_repr};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::{
    files::{FileId, LOG, SHARED_MEMORY, beside, is_gone, resolved},
    hermes_format::os_error,
};

/// A program that has a file of the database open, or that can have one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Holder {
    /// `None` if the search failed, so that nobody knows if there is a program.
    pub(crate) pid: Option<u32>,
    /// The file, or what is known instead of it.
    pub(crate) file: OsString,
}

/// As Python prints a tuple.
impl fmt::Display for Holder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pid = self.pid.map_or(-1, i64::from);
        write!(f, "({pid}, {})", str_repr(&path_text(&self.file)))
    }
}

/// The other programs that have a file of the database open. An error in the search counts as a program: nobody may
/// rebuild a part of the file then.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn foreign_holders(_database: &Path, _hermes_home: Option<&Path>) -> Vec<Holder> {
    vec![Holder {
        pid: None,
        file: "open-file scan unavailable".into(),
    }]
}

/// Whether a program has a deleted log of this database open. A second log beside it would damage the database.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn uses_deleted_log(_database: &Path) -> bool {
    false
}

/// The programs with such a log, each of them one time.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn deleted_log_holders(_database: &Path) -> Vec<u32> {
    Vec::new()
}

/// How many programs have the database itself open, with this one. `None` if nobody can say it.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn count(_database: &Path) -> Option<usize> {
    None
}

/// The same as [`uses_deleted_log`] for this program only. Hermes looks for it only on Linux.
#[cfg(not(target_os = "linux"))]
pub(crate) fn holds_deleted_log(_database: &Path) -> bool {
    false
}

#[cfg(target_os = "linux")]
pub(crate) use linux::{
    count, deleted_log_holders, foreign_holders, holds_deleted_log, uses_deleted_log,
};
#[cfg(target_os = "macos")]
pub(crate) use macos::{count, deleted_log_holders, foreign_holders, uses_deleted_log};

/// Linux writes this after the name of a file that somebody removed. `None` for another name.
pub(crate) fn deleted_path(name: &Path) -> Option<&Path> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let bytes = name.as_os_str().as_bytes().strip_suffix(b" (deleted)")?;
    Some(Path::new(OsStr::from_bytes(bytes)))
}

/// The path goes in as bytes: a [`Holder`] gives the form of Python to its whole text.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn with_path(problem: &str, path: &Path, error: &io::Error) -> OsString {
    let mut text = OsString::from(problem);
    text.push(path);
    text.push(format!(": {}", os_error(error, &[path])));
    text
}

/// The database and the two files beside it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
struct WatchedFiles {
    files: [PathBuf; 3],
    /// The numbers of those that are there. macOS shows the names, and those are enough.
    #[cfg(target_os = "linux")]
    ids: Vec<FileId>,
    /// The disk of the database.
    #[cfg(target_os = "linux")]
    device: Option<u64>,
    /// A file that nobody can look at counts as a program.
    found: Vec<Holder>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl WatchedFiles {
    fn of(database: &Path) -> Self {
        let database = resolved(database);
        let [log, shared_memory] = [LOG, SHARED_MEMORY].map(|suffix| beside(&database, suffix));
        let files = [database, log, shared_memory];
        let ids = files.each_ref().map(|file| FileId::read(file));
        let mut found = Vec::new();
        for (file, id) in files.iter().zip(&ids) {
            match id {
                Ok(_) => {}
                Err(error) if is_gone(error) => {}
                Err(error) => found.push(Holder {
                    pid: None,
                    file: with_path("watched-file stat failed: ", file, error),
                }),
            }
        }
        Self {
            files,
            #[cfg(target_os = "linux")]
            device: ids[0].as_ref().ok().map(|id| id.device),
            #[cfg(target_os = "linux")]
            ids: ids.into_iter().flatten().collect(),
            found,
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::OsString,
        fs, io,
        path::{Path, PathBuf},
        process,
    };

    use tracing::{debug, warn};

    use crate::{
        files::{FileId, LOG, SHARED_MEMORY, beside, is_gone, resolved},
        hermes_format::{LOG as HERMES_LOG, abspath, os_error, show_path},
    };

    use super::{
        super::commands::{can_be_hermes_on, command_line},
        Holder, WatchedFiles, deleted_path, with_path,
    };

    pub(crate) fn foreign_holders(database: &Path, hermes_home: Option<&Path>) -> Vec<Holder> {
        let WatchedFiles {
            files,
            ids,
            device,
            found,
        } = WatchedFiles::of(database);
        let mut search = Search {
            database,
            hermes_home,
            files: &files,
            ids,
            device,
            found,
        };
        search.run(processes());
        search.found
    }

    struct Search<'a> {
        database: &'a Path,
        hermes_home: Option<&'a Path>,
        files: &'a [PathBuf],
        ids: Vec<FileId>,
        device: Option<u64>,
        found: Vec<Holder>,
    }

    impl Search<'_> {
        fn run(&mut self, processes: io::Result<Vec<u32>>) {
            let pids = match processes {
                Ok(pids) => pids,
                Err(error) => {
                    let error = os_error(&error, &[Path::new("/proc")]);
                    warn!(
                        target: "hermes_state_holders",
                        "Could not prove state.db has no foreign holders; deferring structural maintenance: {error}",
                    );
                    self.found.push(Holder {
                        pid: None,
                        file: format!("open-file scan failed: {error}").into(),
                    });
                    return;
                }
            };
            for pid in pids {
                if pid == process::id() {
                    continue;
                }
                let Ok(open_files) = open_files(pid) else {
                    self.suspect(pid, |arguments| {
                        let line: String = arguments.join(" ").chars().take(80).collect();
                        format!("uninspectable holder: {line}").into()
                    });
                    continue;
                };
                for open_file in open_files {
                    self.look_at(pid, &open_file);
                }
            }
        }

        /// A program of another user does not show its files. It counts if it is a Hermes for this home.
        fn suspect(&mut self, pid: u32, file: impl FnOnce(&[String]) -> OsString) {
            if let Some(arguments) = command_line(pid)
                && can_be_hermes_on(&arguments, self.database, self.hermes_home)
            {
                self.found.push(Holder {
                    pid: Some(pid),
                    file: file(&arguments),
                });
            }
        }

        fn look_at(&mut self, pid: u32, open_file: &Path) {
            let name = match fs::read_link(open_file) {
                Ok(name) => name,
                Err(error) if is_gone(&error) => return,
                Err(error) => {
                    let file = with_path("uninspectable descriptor: ", open_file, &error);
                    return self.suspect(pid, |_| file);
                }
            };
            let deleted = deleted_path(&name);
            let has_name = self
                .files
                .iter()
                .any(|file| file == deleted.unwrap_or(&name));
            match FileId::read(open_file) {
                Ok(id) => {
                    let is_old_log =
                        has_name && deleted.is_some() && self.device == Some(id.device);
                    if self.ids.contains(&id) || is_old_log {
                        self.found.push(Holder {
                            pid: Some(pid),
                            file: name.into_os_string(),
                        });
                    }
                }
                Err(error) if is_gone(&error) => {}
                Err(error) => {
                    let error = os_error(&error, &[open_file]);
                    let mut file = OsString::from("uninspectable descriptor: ");
                    file.push(&name);
                    file.push(format!(": {error}"));
                    if has_name {
                        self.found.push(Holder {
                            pid: Some(pid),
                            file,
                        });
                    } else {
                        self.suspect(pid, |_| file);
                    }
                }
            }
        }
    }

    fn processes() -> io::Result<Vec<u32>> {
        process_numbers(fs::read_dir("/proc")?)
    }

    fn process_numbers(
        entries: impl IntoIterator<Item = io::Result<fs::DirEntry>>,
    ) -> io::Result<Vec<u32>> {
        let mut numbers = Vec::new();
        for entry in entries {
            if let Some(pid) = entry?
                .file_name()
                .to_str()
                .and_then(|name| name.parse().ok())
            {
                numbers.push(pid);
            }
        }
        Ok(numbers)
    }

    fn open_files(pid: u32) -> io::Result<Vec<PathBuf>> {
        fs::read_dir(format!("/proc/{pid}/fd"))?
            .map(|entry| Ok(entry?.path()))
            .collect()
    }

    pub(crate) fn uses_deleted_log(database: &Path) -> bool {
        with_deleted_log(database, |pids| pids.next().is_some())
    }

    pub(crate) fn deleted_log_holders(database: &Path) -> Vec<u32> {
        with_deleted_log(database, |pids| pids.collect())
    }

    pub(crate) fn count(database: &Path) -> Option<usize> {
        let database = resolved(database);
        let has_it = |pid: &u32| {
            let open_files = open_files(*pid).unwrap_or_default();
            open_files
                .iter()
                .any(|file| fs::read_link(file).is_ok_and(|name| name == database))
        };
        Some(processes().ok()?.iter().filter(|pid| has_it(pid)).count())
    }

    fn with_deleted_log<T: Default>(
        database: &Path,
        judge: impl FnOnce(&mut dyn Iterator<Item = u32>) -> T,
    ) -> T {
        match processes() {
            Ok(pids) => {
                let files = log_files(database);
                judge(&mut pids.into_iter().filter(|pid| has_deleted(*pid, &files)))
            }
            Err(error) => {
                debug!(
                    target: HERMES_LOG,
                    "deleted-WAL holder scan failed for {}: {}",
                    show_path(database),
                    os_error(&error, &[Path::new("/proc")]),
                );
                T::default()
            }
        }
    }

    pub(crate) fn holds_deleted_log(database: &Path) -> bool {
        has_deleted(process::id(), &log_files(database))
    }

    /// The two files of the log, with each name that `SQLite` can give them when the path has a link.
    fn log_files(database: &Path) -> Vec<PathBuf> {
        let database = abspath(database);
        let folder = database.parent().map(resolved);
        let in_folder = folder
            .zip(database.file_name())
            .map(|(folder, name)| folder.join(name));
        let names = [Some(database.clone()), in_folder, Some(resolved(&database))];
        names
            .into_iter()
            .flatten()
            .flat_map(|name| [beside(&name, LOG), beside(&name, SHARED_MEMORY)])
            .collect()
    }

    fn has_deleted(pid: u32, files: &[PathBuf]) -> bool {
        let open_files = open_files(pid).unwrap_or_default();
        open_files.iter().any(|open_file| {
            let Ok(name) = fs::read_link(open_file) else {
                return false;
            };
            deleted_path(&name).is_some_and(|name| {
                let file = files.iter().find(|file| *file == name);
                file.is_some_and(|file| is_other_file(open_file, file))
            })
        })
    }

    /// Some disks say `(deleted)` for a file that is there. So only the numbers of the two files count.
    fn is_other_file(open_file: &Path, file: &Path) -> bool {
        match FileId::read(open_file) {
            Err(error) => !is_gone(&error),
            Ok(id) => FileId::read(file).ok() != Some(id),
        }
    }

    /// The cases of `test_state_db_repair_live_writer_guard.py`, `test_state_db_holders.py` and
    /// `test_deleted_wal_generation_guard.py`. A link in a test folder stands for an open file in `/proc`.
    #[cfg(test)]
    mod tests {
        use std::{
            os::unix::{fs::symlink, process::CommandExt},
            process::{Child, Command, Stdio},
        };

        use crate::testing::wait_for_name;

        use super::*;

        #[test]
        fn an_interrupted_scan_keeps_an_unknown_holder() {
            let mut search = Search {
                database: Path::new("state.db"),
                hermes_home: None,
                files: &[],
                ids: vec![],
                device: None,
                found: vec![Holder {
                    pid: Some(42),
                    file: "state.db".into(),
                }],
            };
            search.run(process_numbers([Err(io::Error::other("interrupted"))]));
            assert_eq!(search.found.len(), 2);
            assert_eq!(search.found[1].pid, None);
            assert_eq!(search.found[1].file, "open-file scan failed: interrupted");
        }

        fn look_at(pid: u32, open_file: &Path, database: &Path) -> Vec<Holder> {
            let files = [
                database.to_owned(),
                beside(database, LOG),
                beside(database, SHARED_MEMORY),
            ];
            let mut search = Search {
                database,
                hermes_home: database.parent(),
                files: &files,
                ids: files
                    .iter()
                    .filter_map(|file| FileId::read(file).ok())
                    .collect(),
                device: FileId::read(database).ok().map(|id| id.device),
                found: Vec::new(),
            };
            search.look_at(pid, open_file);
            search.found
        }

        /// A program with the name `hermes` that lives until its input ends.
        fn hermes() -> Child {
            let child = Command::new("cat")
                .arg0("hermes")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            wait_for_name(child.id(), "hermes");
            child
        }

        #[test]
        fn the_number_of_an_open_file_counts_and_not_its_name() {
            let home = tempfile::tempdir().unwrap();
            let [database, other, alias, open_file] =
                ["state.db", "other", "alias", "7"].map(|name| home.path().join(name));
            fs::write(&database, "").unwrap();
            fs::write(&other, "").unwrap();
            fs::hard_link(&database, &alias).unwrap();
            symlink(&alias, &open_file).unwrap();
            let found = look_at(7, &open_file, &database);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].pid, Some(7));
            assert_eq!(Path::new(&found[0].file), alias);
            fs::remove_file(&open_file).unwrap();
            symlink(&other, &open_file).unwrap();
            assert_eq!(look_at(7, &open_file, &database), []);
            // The file ended in the middle of the search.
            fs::remove_file(&other).unwrap();
            assert_eq!(look_at(7, &open_file, &database), []);
            fs::remove_file(&open_file).unwrap();
            assert_eq!(look_at(7, &open_file, &database), []);
        }

        #[test]
        fn an_open_file_that_nobody_can_inspect_counts_with_a_known_name_or_a_hermes() {
            let home = tempfile::tempdir().unwrap();
            let [database, open_file, no_link] =
                ["state.db", "7", "8"].map(|name| home.path().join(name));
            fs::write(&no_link, "").unwrap();
            let own = process::id();
            let mut hermes = hermes();
            // A link to itself gives an error that does not mean that the file is gone.
            symlink(&database, &database).unwrap();
            symlink(&database, &open_file).unwrap();
            for (pid, open_file, database, is_found) in [
                (own, &open_file, &database, true),
                (own, &open_file, &home.path().join("x.db"), false),
                (hermes.id(), &open_file, &home.path().join("x.db"), true),
                (own, &no_link, &database, false),
                (hermes.id(), &no_link, &database, true),
            ] {
                let found = look_at(pid, open_file, database);
                assert_eq!(found.len(), usize::from(is_found), "{pid} {open_file:?}");
                for holder in found {
                    assert_eq!(holder.pid, Some(pid));
                    assert!(
                        holder
                            .file
                            .to_string_lossy()
                            .starts_with("uninspectable descriptor: ")
                    );
                }
            }
            let unknown = foreign_holders(&database, None);
            assert!(unknown.iter().any(|holder| {
                let text = holder.to_string();
                holder.pid.is_none() && text.starts_with("(-1, \"watched-file stat failed: ")
            }));
            drop(hermes.stdin.take());
            hermes.wait().unwrap();
        }

        #[test]
        fn deleted_sidecars_keep_non_utf8_names() -> io::Result<()> {
            use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
            let home = tempfile::tempdir()?;
            let folder = home.path().join(OsStr::from_bytes(b"home\xff"));
            fs::create_dir(&folder)?;
            let database = folder.join("state.db");
            fs::write(&database, "")?;
            for suffix in [LOG, SHARED_MEMORY] {
                let path = beside(&database, suffix);
                let file = fs::File::create(&path)?;
                fs::remove_file(&path)?;
                assert!(holds_deleted_log(&database));
                assert!(uses_deleted_log(&database));
                assert!(!holds_deleted_log(Path::new(&*database.to_string_lossy())));
                drop(file);
            }
            Ok(())
        }

        #[test]
        fn a_file_that_is_there_is_not_deleted() {
            let home = tempfile::tempdir().unwrap();
            let [log, open_file, loop_link] =
                ["state.db-wal", "7", "loop"].map(|name| home.path().join(name));
            fs::write(&log, "").unwrap();
            symlink(&log, &open_file).unwrap();
            assert!(!is_other_file(&open_file, &log));
            fs::remove_file(&open_file).unwrap();
            assert!(!is_other_file(&open_file, &log));
            symlink(&loop_link, &loop_link).unwrap();
            assert!(is_other_file(&loop_link, &log));
        }
    }
}
