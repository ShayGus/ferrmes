//! Files on the disk: open, check, copy.

use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::path_of;
use crate::gateway::files::resolve;

/// The part of a file that is in memory at one time.
const PART: usize = 1024 * 1024;

/// A file that the queue keeps.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Kept {
    pub(super) path: String,
    pub(super) sha256: String,
    pub(super) size: u64,
}

fn wrong(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text)
}

/// Opens a file, and nothing else: no link, no folder and no pipe.
pub(super) fn open(path: &Path) -> io::Result<File> {
    if !path.is_absolute() || path.is_symlink() {
        return Err(wrong("native media must be a local regular file"));
    }
    let flags = OFlags::NONBLOCK | OFlags::NOFOLLOW;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(wrong("native media must be a regular file"))
    }
}

/// Reads all bytes, and gives each part to `take`. The answer is the check sum and the number of bytes.
fn read_all(
    mut file: File,
    mut take: impl FnMut(&[u8], u64) -> io::Result<()>,
) -> io::Result<(String, u64)> {
    let (mut sum, mut size) = (Sha256::new(), 0);
    let mut part = vec![0; PART];
    loop {
        let count = match file.read(&mut part) {
            Ok(0) => return Ok((base16ct::lower::encode_string(&sum.finalize()), size)),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let bytes = part.get(..count).unwrap_or_default();
        size += count as u64;
        take(bytes, size)?;
        sum.update(bytes);
    }
}

pub(super) fn sha256(path: &Path) -> io::Result<String> {
    read_all(open(path)?, |_, _| Ok(())).map(|(sum, _)| sum)
}

/// Copies a file into the open file `to`, up to `most` bytes. No limit is `None`.
pub(super) fn copy(from: File, mut to: File, most: Option<u64>) -> io::Result<(String, u64)> {
    let copied = read_all(from, |bytes, size| {
        if most.is_some_and(|most| size > most) {
            return Err(wrong("the file is too large"));
        }
        to.write_all(bytes)
    })?;
    to.sync_all()?;
    Ok(copied)
}

/// A new file with a name that nobody uses. Only this user can read it.
pub(super) fn new_file(folder: &Path) -> io::Result<(File, PathBuf)> {
    let file = tempfile::Builder::new()
        .prefix(".capture-")
        .permissions(Permissions::from_mode(0o600))
        .tempfile_in(folder)?;
    file.keep().map_err(|problem| problem.error)
}

/// Checks that a kept file is still the same, and in its own place.
pub(super) fn check(file: &Kept, root: &Path) -> io::Result<String> {
    let path = path_of(&file.path);
    let folder = path.parent();
    if folder.and_then(Path::parent) != Some(root)
        || resolve(&path) != path
        || folder.and_then(Path::file_name) != Some(file.sha256.as_ref())
    {
        return Err(wrong("foreign media reference"));
    }
    let source = open(&path)?;
    if source.metadata()?.len() != file.size {
        return Err(wrong("changed media size"));
    }
    if read_all(source, |_, _| Ok(()))?.0 != file.sha256 {
        return Err(wrong("changed media bytes"));
    }
    Ok(path.to_string_lossy().into_owned())
}

/// The disk and the number of a file. Two names of one file have the same.
pub(super) fn identity(path: &Path) -> io::Result<(u64, u64)> {
    let known = fs::symlink_metadata(path)?;
    if !known.is_file() || known.ino() == 0 {
        return Err(wrong("uncertain native file identity"));
    }
    Ok((known.dev(), known.ino()))
}

/// The time of the last change, in seconds.
pub(super) fn changed_at(path: &Path) -> io::Result<f64> {
    let known = fs::symlink_metadata(path)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "`st_mtime` of Python is a float too"
    )]
    let (seconds, parts) = (known.mtime() as f64, known.mtime_nsec() as f64);
    Ok(parts.mul_add(1e-9, seconds))
}

/// All files two levels below a folder.
pub(super) fn two_levels(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    if !root.is_dir() {
        return Ok(found);
    }
    for folder in fs::read_dir(root)? {
        let folder = folder?.path();
        if folder.is_dir()
            && let Ok(files) = fs::read_dir(folder)
        {
            found.extend(files.filter_map(Result::ok).map(|file| file.path()));
        }
    }
    Ok(found)
}
