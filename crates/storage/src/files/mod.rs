//! The files of a database: `state.db`, and the two files beside it that `SQLite` makes for a write-ahead log.
//!
//! `SQLite` locks parts of `state.db` and of `state.db-shm`. The system drops all locks that a program has on a file when
//! the program closes that file one time, also if other code of it opened the file. So nothing here opens and closes one
//! of these files while the program has a connection to it.

pub(crate) mod folder;
pub(crate) mod header;
pub(crate) mod live;
pub(crate) mod lock_file;
pub(crate) mod log_header;
pub(crate) mod own;
pub(crate) mod private;
pub(crate) mod range_locks;
pub(crate) mod rescue;
pub(crate) mod set_aside;
pub(crate) mod writable;

use std::{
    ffi::OsString,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf, absolute},
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use rustix::io::Errno;

/// The write-ahead log.
pub(crate) const LOG: &str = "-wal";
/// The memory that all programs share for the write-ahead log.
pub(crate) const SHARED_MEMORY: &str = "-shm";

/// The path of a file beside the database.
pub(crate) fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// The folder of a file. A name without a folder is in the present one.
pub(crate) fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The path without links, also if parts of it are missing, as `Path.resolve` of Python gives it.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    /// Linux stops at so many links too.
    const MOST_LINKS: usize = 40;

    // This function of macOS also gives the name on the disk for one with other large and small letters. Python does not.
    if !cfg!(target_os = "macos")
        && let Ok(path) = path.canonicalize()
    {
        return path;
    }
    let mut resolved = PathBuf::new();
    let mut links = 0;
    // The next part is the last one.
    let mut rest = Vec::new();
    let add = |rest: &mut Vec<OsString>, path: &Path| {
        rest.extend(
            path.components()
                .rev()
                .map(|part| part.as_os_str().to_owned()),
        );
    };
    add(&mut rest, absolute(path).as_deref().unwrap_or(path));
    while let Some(part) = rest.pop() {
        if part == ".." {
            resolved.pop();
            continue;
        }
        resolved.push(&part);
        // A link can name something that is missing.
        if links < MOST_LINKS
            && let Ok(target) = fs::read_link(&resolved)
        {
            links += 1;
            resolved.pop();
            add(&mut rest, &target);
        }
    }
    resolved
}

/// What makes a file the same file, also after somebody gave it another name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileId {
    pub(crate) device: u64,
    pub(crate) inode: u64,
}

impl FileId {
    /// `None` if there is no file, or if the disk has no numbers for its files.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        Self::read(path).ok()?.known()
    }

    pub(crate) fn read(path: &Path) -> io::Result<Self> {
        fs::metadata(path).map(|metadata| (&metadata).into())
    }

    fn known(self) -> Option<Self> {
        (self.device != 0 && self.inode != 0).then_some(self)
    }
}

impl From<&fs::Metadata> for FileId {
    fn from(metadata: &fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }
}

/// A file or a program can go away while somebody looks at it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn is_gone(error: &io::Error) -> bool {
    [Errno::NOENT, Errno::SRCH]
        .iter()
        .any(|gone| error.raw_os_error() == Some(gone.raw_os_error()))
}

impl From<&nix::sys::stat::FileStat> for FileId {
    fn from(stat: &nix::sys::stat::FileStat) -> Self {
        // On macOS this number has a sign, and `MetadataExt::dev` gives it in the same way.
        #[cfg(target_os = "macos")]
        let device = i64::from(stat.st_dev).cast_unsigned();
        #[cfg(not(target_os = "macos"))]
        let device = stat.st_dev;
        Self {
            device,
            inode: stat.st_ino,
        }
    }
}

/// The numbers of the two files beside a database.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SideFiles {
    pub(crate) log: Option<FileId>,
    pub(crate) shared_memory: Option<FileId>,
}

impl SideFiles {
    pub(crate) fn of(path: &Path) -> Self {
        Self {
            log: FileId::of(&beside(path, LOG)),
            shared_memory: FileId::of(&beside(path, SHARED_MEMORY)),
        }
    }

    pub(crate) fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// Whether each file that was there is still the same one.
    pub(crate) fn are_still_at(self, path: &Path) -> bool {
        let now = Self::of(path);
        let is_same = |before: Option<FileId>, now| before.is_none() || before == now;
        is_same(self.log, now.log) && is_same(self.shared_memory, now.shared_memory)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// `Path.resolve` of Python 3.14 gives the same paths.
    #[test]
    fn a_circle_of_links_stays_in_the_path() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        for (link, target) in [("own", "own"), ("one", "two"), ("two", "one")] {
            symlink(target, home.join(link)).unwrap();
        }
        for name in ["own", "own/state.db", "one/state.db", "two/state.db"] {
            assert_eq!(resolved(&home.join(name)), home.join(name));
        }
    }

    #[test]
    fn a_disk_without_numbers_for_its_files_gives_none() {
        for (device, inode, is_known) in [(1, 2, true), (0, 2, false), (1, 0, false)] {
            let id = FileId { device, inode };
            assert_eq!(id.known(), is_known.then_some(id));
        }
    }
}
