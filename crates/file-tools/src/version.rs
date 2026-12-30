//! What a file was at one time: its place on the disk, its times and the hash of its bytes.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

use rustix::fs::OFlags;
use sha2::{Digest, Sha256};

use crate::posix::os;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Fingerprint {
    pub(crate) fn of(found: &fs::Metadata) -> Self {
        Self {
            device: found.dev(),
            inode: found.ino(),
            size: found.size(),
            modified: (found.mtime(), found.mtime_nsec()),
            changed: (found.ctime(), found.ctime_nsec()),
        }
    }

    pub(crate) fn read(path: &str) -> Option<Self> {
        fs::metadata(os(path)).ok().as_ref().map(Self::of)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Version {
    pub(crate) fingerprint: Fingerprint,
    pub(crate) sha256: [u8; 32],
}

impl Version {
    /// Nothing if `path` is no file, or if the file changed at the same time.
    pub(crate) fn read(path: &str) -> Option<Self> {
        if !fs::metadata(os(path)).ok()?.is_file() {
            return None;
        }
        let mut file = open_file(path).ok()??;
        let before = Fingerprint::of(&file.metadata().ok()?);
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => hash.update(&buffer[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
        let version = Self {
            fingerprint: before,
            sha256: hash.finalize().into(),
        };
        (Fingerprint::read(path)? == before).then_some(version)
    }

    pub(crate) fn sha256_hex(&self) -> String {
        base16ct::lower::encode_string(&self.sha256)
    }
}

/// Opens a file that has bytes on the disk. `None` for a folder, a pipe or a device: reading them can wait for ever, so
/// the open does not wait either. A program that already waits for a reader of a pipe loses it again, as in Hermes.
pub(crate) fn open_file(path: &str) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
        .open(os(path))?;
    Ok(file.metadata()?.is_file().then_some(file))
}
