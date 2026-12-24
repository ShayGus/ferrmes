//! Locks between the programs of Hermes: a file that one program holds with `flock`. It is a part of
//! `pm/filesystem.py`.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};

use rustix::{
    fs::{FlockOperation, flock},
    io::Errno,
};
use tokio::time::sleep;

/// Waits until no other program has this file. The lock ends with the [`File`].
pub(crate) async fn hold(file: File) -> io::Result<File> {
    loop {
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => return Ok(file),
            // The kernel can wait too, but then nobody can cancel the work. Python asks again and again too.
            Err(Errno::AGAIN) => sleep(Duration::from_millis(50)).await,
            Err(error) => return Err(error.into()),
        }
    }
}

/// A lock that has a new place. Programs of an older version know only the old one.
pub(crate) struct MovedLock {
    _files: Vec<File>,
}

impl MovedLock {
    pub(crate) async fn take(old: &Path, new: &Path) -> io::Result<Self> {
        let old = match at(old, true).await {
            Ok(file) => Some(file),
            Err(error) if is_read_only(&error) => match at(old, false).await {
                Ok(file) => Some(file),
                Err(error) if is_read_only(&error) || error.kind() == ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            },
            Err(error) => return Err(error),
        };
        let new = at(new, true).await?;
        let files = old.into_iter().chain([new]).collect();
        Ok(Self { _files: files })
    }
}

fn is_read_only(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    )
}

/// Takes the lock of a file. Without `can_make`, the file must be there, and it is only read.
async fn at(path: &Path, can_make: bool) -> io::Result<File> {
    loop {
        if can_make && let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(can_make)
            .create(can_make)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        let file = hold(file).await?;
        // The one that held it can delete the file. Then the next program locks another file.
        match fs::metadata(path) {
            Ok(now) if is_same(&now, &file.metadata()?) => return Ok(file),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
}

fn is_same(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}
