//! Checks before the first connection that this user can write to the files.

use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use rustix::fs::{Access, access};
use tracing::info;

use crate::{
    StoreError,
    hermes_format::{LOG, show_path},
};

use super::{LOG as WRITE_AHEAD_LOG, SHARED_MEMORY, beside, folder_of, resolved};

/// Gives this user the right to write to the folder and to the files, but only in the Hermes home. A file in another
/// place stays as it is, and the error names it.
///
/// Without this check, `SQLite` only says that the database cannot be changed. To delete the log would seem to help,
/// but it can have data that is not in the database yet.
pub(crate) fn check(path: &Path, label: &str, home: Option<&Path>) -> Result<(), StoreError> {
    check_folder(path, label, home)?;
    for file in [
        path.to_owned(),
        beside(path, WRITE_AHEAD_LOG),
        beside(path, SHARED_MEMORY),
    ] {
        if file.is_file() {
            check_one(&file, Kind::File, label, home)?;
        }
    }
    Ok(())
}

/// `SQLite` makes files beside the database, so it needs the folder too.
pub(crate) fn check_folder(
    path: &Path,
    label: &str,
    home: Option<&Path>,
) -> Result<(), StoreError> {
    let folder = folder_of(path);
    if folder.is_dir() {
        check_one(folder, Kind::Folder, label, home)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Folder,
}

fn check_one(path: &Path, kind: Kind, label: &str, home: Option<&Path>) -> Result<(), StoreError> {
    // The last close of another program can have deleted the file a moment ago, or made it again.
    if is_writable(path) || !path.exists() || is_writable(path) {
        return Ok(());
    }
    let (name, search, rights) = match kind {
        Kind::File => ("file", "", 0o600),
        Kind::Folder => ("directory", "x", 0o700),
    };
    let is_in_home = home.is_some_and(|home| resolved(path).starts_with(resolved(home)));
    if is_in_home && add_rights(path, rights).is_ok() && is_writable(path) {
        info!(
            target: LOG,
            "{label} preflight: repaired read-only {} (chmod u+rw{search})",
            show_path(path),
        );
        return Ok(());
    }
    let is_log = path
        .as_os_str()
        .as_encoded_bytes()
        .ends_with(WRITE_AHEAD_LOG.as_bytes());
    let note = if is_log {
        " Do NOT delete the -wal file — it contains committed data that will be merged into the database once it is \
         writable."
    } else {
        ""
    };
    let path = show_path(path);
    Err(StoreError::NotWritable(format!(
        "{label} is not writable: {name} {path} is read-only for this user. ferrmes needs read-write access to open the \
         database. Fix with: chmod u+rw{search} '{path}' (files owned by another user may need sudo/chown).{note}"
    )))
}

fn is_writable(path: &Path) -> bool {
    access(path, Access::READ_OK | Access::WRITE_OK).is_ok()
}

fn add_rights(path: &Path, rights: u32) -> std::io::Result<()> {
    let mode = fs::metadata(path)?.permissions().mode();
    fs::set_permissions(path, Permissions::from_mode(mode | rights))
}
