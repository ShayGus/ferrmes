//! Keeps the write-ahead log alive while this program uses it.
//!
//! `SQLite` holds two locks for each open log: one on a part of the database, and one on a byte of the shared memory.
//! Another program deletes the log at its last close only if it gets both. But the system drops these locks when any
//! code of this program opens and closes one of the files (`https://sqlite.org/howtocorrupt.html`, 2.2). Then this
//! program would write on into a deleted log.
//!
//! So this holds the same two parts with locks of another kind. They belong to the open file and not to the program, and
//! a close of the file in another place does not touch them. They are on the open files of `SQLite` itself, so they end
//! with them.

use std::{fs, os::fd::RawFd, path::Path};

use nix::sys::stat::fstat;

use super::FileId;

/// The locks that one open database has.
#[derive(Debug, Default)]
pub(crate) struct RangeLocks {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    held: Vec<(FileId, system::Part)>,
}

impl RangeLocks {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Locks the files that this program has open now. It can be called again, for example after `SQLite` made the shared
    /// memory.
    pub(crate) fn hold(&mut self, path: &Path) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        system::hold(path, &mut self.held);
    }

    /// Gives the locks back to `SQLite`. This must come before the close of the connection, so that the last close can
    /// delete the log.
    pub(crate) fn release(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        system::release(&mut self.held);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl RangeLocks {
    pub(crate) fn is_empty(&self) -> bool {
        true
    }
}

/// Where the system shows the open files of this program.
const OWN_FILES: &str = if cfg!(target_os = "linux") {
    "/proc/self/fd"
} else {
    "/dev/fd"
};

/// The files that this program has open.
pub(crate) fn own_files() -> Vec<(RawFd, FileId)> {
    let Ok(entries) = fs::read_dir(OWN_FILES) else {
        return Vec::new();
    };
    // On macOS the path of an open file has the numbers of `/dev`, so this asks for those of the file itself.
    let files = entries.filter_map(|entry| {
        let number = entry.ok()?.file_name().to_str()?.parse().ok()?;
        Some((number, (&fstat(number).ok()?).into()))
    });
    files.collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod system {
    use std::{
        collections::HashMap,
        io,
        os::fd::RawFd,
        path::Path,
        sync::{LazyLock, Mutex, PoisonError},
    };

    use nix::{
        fcntl::{FcntlArg, fcntl},
        libc,
    };
    use tracing::debug;

    use crate::hermes_format::{LOG, os_error, show_path};

    use super::super::{SHARED_MEMORY, beside};
    use super::{FileId, own_files};

    /// A part of a file: its first byte, and its length.
    pub(super) type Part = (i64, i64);

    /// The parts that `SQLite` locks. The numbers are in its file `os_unix.c`.
    const PART_OF_DATABASE: Part = (0x4000_0002, 510);
    const PART_OF_SHARED_MEMORY: Part = (128, 1);

    /// How many databases of this program hold each file. They share the locks, so only the last one unlocks.
    static HOLDERS: LazyLock<Mutex<HashMap<FileId, usize>>> = LazyLock::new(Mutex::default);

    pub(super) fn hold(path: &Path, held: &mut Vec<(FileId, Part)>) {
        let parts = [
            (path.to_owned(), PART_OF_DATABASE),
            (beside(path, SHARED_MEMORY), PART_OF_SHARED_MEMORY),
        ];
        let parts: Vec<_> = parts
            .into_iter()
            .filter_map(|(path, part)| Some((FileId::read(&path).ok()?, part)))
            .collect();
        let mut holders = HOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        let locked = for_each_own(&parts, |file, id, part| {
            let is_locked = match lock(file, Lock::OfFile, part) {
                Ok(()) => true,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
                Err(error) => return Err(error),
            };
            if is_locked && !held.iter().any(|(known, _)| *known == id) {
                held.push((id, part));
                *holders.entry(id).or_default() += 1;
            }
            Ok(())
        });
        if let Err(error) = locked {
            let error = os_error(&error, &[]);
            debug!(target: LOG, "WAL lock guard unavailable for {}: {error}", show_path(path));
        }
    }

    pub(super) fn release(held: &mut Vec<(FileId, Part)>) {
        let mut holders = HOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|(id, _)| {
            let others = holders.get(id).map_or(0, |count| count - 1);
            if others == 0 {
                holders.remove(id);
            } else {
                holders.insert(*id, others);
            }
            others == 0
        });
        // First the lock that `SQLite` believes it has, and then without the other one. So the file is never without a
        // lock while the connection is open. A fault here leaves a lock that ends with the connection.
        for_each_own(held, |file, _, part| {
            lock(file, Lock::OfProgram, part)?;
            lock(file, Lock::None, part)
        })
        .ok();
        held.clear();
    }

    fn for_each_own(
        parts: &[(FileId, Part)],
        mut work: impl FnMut(RawFd, FileId, Part) -> io::Result<()>,
    ) -> io::Result<()> {
        if parts.is_empty() {
            return Ok(());
        }
        for (file, id) in own_files() {
            if let Some((_, part)) = parts.iter().find(|(known, _)| *known == id) {
                work(file, id, *part)?;
            }
        }
        Ok(())
    }

    #[derive(Clone, Copy)]
    enum Lock {
        /// For readers. It belongs to the open file.
        OfFile,
        /// For readers. It belongs to the program, as the locks of `SQLite` do.
        OfProgram,
        /// Ends a lock that belongs to the open file.
        None,
    }

    /// Does not wait. `rustix` can only lock a complete file. Since version 0.30, `nix` needs a type for the number of
    /// the file that only `unsafe` code can make.
    fn lock(file: RawFd, lock: Lock, (start, length): Part) -> io::Result<()> {
        let kind = match lock {
            Lock::OfFile | Lock::OfProgram => libc::F_RDLCK,
            Lock::None => libc::F_UNLCK,
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the system has these small numbers in short fields"
        )]
        let range = libc::flock {
            l_type: kind as libc::c_short,
            l_whence: libc::SEEK_SET as libc::c_short,
            l_start: start,
            l_len: length,
            l_pid: 0,
        };
        match lock {
            Lock::OfProgram => fcntl(file, FcntlArg::F_SETLK(&range))?,
            #[cfg(target_os = "linux")]
            Lock::OfFile | Lock::None => fcntl(file, FcntlArg::F_OFD_SETLK(&range))?,
            #[cfg(target_os = "macos")]
            Lock::OfFile | Lock::None => {
                return ferrmes_open_file_lock::set_lock(file, &range);
            }
        };
        Ok(())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use rusqlite::Connection;

    use crate::testing::open_in_other_program;

    use super::{super::SHARED_MEMORY, *};

    fn open_with_log(path: &Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS sessions (id)")
            .unwrap();
        conn
    }

    /// What another part of this program can do by mistake.
    fn drop_locks_of_sqlite(path: &Path) {
        for file in [path.to_owned(), super::super::beside(path, SHARED_MEMORY)] {
            drop(File::open(file).unwrap());
        }
    }

    /// Whether the log stays when another program opens and closes the database.
    fn keeps_log(path: &Path) -> bool {
        let mut program = open_in_other_program(path, "SELECT 1").unwrap();
        drop(program.stdin.take());
        assert!(program.wait().unwrap().success());
        fs::exists(super::super::beside(path, SHARED_MEMORY)).unwrap()
    }

    #[test]
    fn without_these_locks_another_program_deletes_the_log() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let _conn = open_with_log(&path);
        assert!(keeps_log(&path));
        drop_locks_of_sqlite(&path);
        assert!(!keeps_log(&path));
    }

    #[test]
    fn the_log_stays_until_the_last_store_gives_its_locks_back() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let _conn = open_with_log(&path);
        let [mut first, mut second] = [RangeLocks::default(), RangeLocks::default()];
        assert!(first.is_empty());
        first.hold(&path);
        first.hold(&path);
        second.hold(&path);
        assert!(!first.is_empty());
        first.release();
        assert!(first.is_empty());
        drop_locks_of_sqlite(&path);
        assert!(keeps_log(&path));
        // The connection is still open, so the locks of SQLite come back.
        second.release();
        assert!(keeps_log(&path));
        drop_locks_of_sqlite(&path);
        assert!(!keeps_log(&path));
    }
}
