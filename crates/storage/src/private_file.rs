//! Keeps the database away from other users of the computer.

use std::{
    fs::{self, OpenOptions, Permissions},
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use rustix::process::geteuid;

use crate::StoreError;

/// Only the owner can read and change the file.
const OWNER_ONLY: u32 = 0o600;
/// What `SQLite` adds to the name of the database for the two files beside it.
const SIDE_FILES: [&str; 2] = ["-wal", "-shm"];

/// Makes the file if it is missing, and takes the rights of other users away from it and from the files beside it.
pub(crate) fn make_private(path: &Path) -> Result<(), StoreError> {
    create_if_missing(path).map_err(|source| file_error(path, source))?;
    // The owner can keep the database on another disk.
    if !is_link_of_owner(path) {
        restrict(path).map_err(|source| file_error(path, source))?;
    }
    for suffix in SIDE_FILES {
        let mut side_file = path.as_os_str().to_owned();
        side_file.push(suffix);
        let side_file = PathBuf::from(side_file);
        restrict(&side_file).map_err(|source| file_error(&side_file, source))?;
    }
    Ok(())
}

fn file_error(path: &Path, source: io::Error) -> StoreError {
    StoreError::File {
        path: path.to_owned(),
        source,
    }
}

fn create_if_missing(path: &Path) -> io::Result<()> {
    // An existing file is not opened here: a close would drop the locks that this program has on it.
    let created = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(OWNER_ONLY)
        .open(path);
    match created {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

/// This user made the link and owns the file behind it.
fn is_link_of_owner(path: &Path) -> bool {
    let owner = geteuid().as_raw();
    fs::symlink_metadata(path).is_ok_and(|link| link.is_symlink() && link.uid() == owner)
        && fs::metadata(path).is_ok_and(|target| target.uid() == owner)
}

/// Takes the rights of other users away from a file. A missing file is fine. A link is refused, because somebody else
/// can use it as a trap.
fn restrict(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if metadata.is_symlink() {
        return Err(io::Error::other("it is a link that this user did not make"));
    }
    if metadata.is_file() {
        fs::set_permissions(path, Permissions::from_mode(OWNER_ONLY))?;
    }
    Ok(())
}
