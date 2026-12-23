//! Reads and writes small files as Hermes does it.

use std::{
    fs::{self, Permissions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::Path,
};

use rustix::io::Errno;
use serde::Serialize;
use serde_json::{Map, Value};
use tempfile::NamedTempFile;

use super::python::write_pretty_json;

const ONLY_OWNER: u32 = 0o600;

/// The JSON object in a file. `None` if there is no file, or if it holds something else.
pub(super) fn read_object(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Replaces a JSON file, with the text that Hermes writes. It makes a missing folder.
pub(super) fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    replace_file(path, |file| write_pretty_json(file, value))
}

/// Replaces a file in one step, so that a reader never sees a part of it.
///
/// The file keeps its rights. The folder and the settings of the user give the rights of a new one.
pub(super) fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, 0o666, |file| {
        if let Ok(old) = fs::metadata(path) {
            // Only root can give a file to another user. As in Hermes, it is no problem if it does not work.
            chown(file.path(), Some(old.uid()), Some(old.gid())).ok();
            file.as_file().set_permissions(old.permissions())?;
        }
        write(file)
    })
}

/// The same for a file that only this user can read.
pub(super) fn replace_private_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, ONLY_OWNER, write)
}

fn replace_file_with(
    path: &Path,
    mode: u32,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    // A link stays, and its file gets the new content.
    let link = fs::canonicalize(path).ok().filter(|_| path.is_symlink());
    let path = link.as_deref().unwrap_or(path);
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::Builder::new()
        .permissions(Permissions::from_mode(mode))
        .tempfile_in(folder)?;
    write(&mut file)?;
    file.flush()?;
    file.as_file().sync_all()?;
    match file.persist(path) {
        Ok(_) => Ok(()),
        // A container can hold the file itself, and then only its content can change.
        Err(problem)
            if [Errno::BUSY, Errno::XDEV]
                .map(io::Error::from)
                .iter()
                .any(|kind| kind.raw_os_error() == problem.error.raw_os_error()) =>
        {
            fs::copy(problem.file.path(), path)?;
            Ok(())
        }
        Err(problem) => Err(problem.error),
    }
}
