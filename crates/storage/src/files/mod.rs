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
pub(crate) mod private;
pub(crate) mod range_locks;
pub(crate) mod rescue;
pub(crate) mod set_aside;
pub(crate) mod writable;

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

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

/// The path without links, also if the last parts of it are missing.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut known = path;
    loop {
        if let Ok(mut resolved) = known.canonicalize() {
            resolved.extend(missing.iter().rev());
            return resolved;
        }
        let (Some(folder), Some(name)) = (known.parent(), known.file_name()) else {
            return path.to_owned();
        };
        missing.push(name);
        known = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder
        };
    }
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
    use super::*;

    #[test]
    fn a_disk_without_numbers_for_its_files_gives_none() {
        for (device, inode, is_known) in [(1, 2, true), (0, 2, false), (1, 0, false)] {
            let id = FileId { device, inode };
            assert_eq!(id.known(), is_known.then_some(id));
        }
    }
}
