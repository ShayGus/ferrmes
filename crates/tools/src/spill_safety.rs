//! Makes the files and folders for long outputs, so that no link leads a write to another file of the user.
//!
//! A new file is only made where nothing is, not even a link to nothing. An old file goes away first: this removes a
//! link, never the file behind it. Ported from Hermes Agent v1.0.8 `utils/spill_safety.py` (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, ErrorKind, Write as _},
    os::unix::fs::{
        DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
    },
    path::Path,
};

use rustix::{fs::OFlags, process::getuid};

/// The bits of a mode that say who can do what.
const ALL_MODE_BITS: u32 = 0o7777;

/// Who can use a folder for long outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Only the user. For outputs that can have keys. An older folder loses the rights of all others.
    Private,
    /// The same, but the group keeps its rights on an older folder. For a home that a group shares.
    PrivateOrGroup,
    /// As the settings of the system say. For folders that a container can see.
    Usual,
}

/// Makes a folder with its parents.
///
/// # Errors
///
/// If the last part of the path is a link or a file, or if the disk refuses.
pub fn ensure_spill_dir(path: &Path, access: Access) -> io::Result<()> {
    let is_private = access != Access::Usual;
    make_dir(path, if is_private { 0o700 } else { 0o777 })?;
    let found = fs::symlink_metadata(path)?;
    if !found.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotADirectory,
            format!(
                "spill dir is not a directory (symlink?): {}",
                path.display()
            ),
        ));
    }
    let mode = found.mode() & ALL_MODE_BITS;
    let wanted = if access == Access::PrivateOrGroup {
        mode & !0o007
    } else {
        0o700
    };
    if is_private && mode != wanted {
        fs::set_permissions(path, Permissions::from_mode(wanted))?;
    }
    Ok(())
}

/// Makes a folder in a place that all users share, such as `/tmp`, and checks that it belongs to this user. Others can
/// guess such a name and make the folder first.
///
/// # Errors
///
/// If it is a link, a file or the folder of another user, or if the disk refuses.
pub fn ensure_owned_private_dir(path: &Path) -> io::Result<()> {
    make_dir(path, 0o700)?;
    let refuse = |why: String| {
        let text = format!("refusing to use {}: {why}", path.display());
        Err(io::Error::new(ErrorKind::PermissionDenied, text))
    };
    let found = fs::symlink_metadata(path)?;
    if !found.is_dir() {
        return refuse("not a real directory (symlink?)".to_owned());
    }
    if found.uid() != getuid().as_raw() {
        return refuse(format!("owned by another user (uid {})", found.uid()));
    }
    if found.mode() & 0o077 != 0 {
        fs::set_permissions(path, Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Makes a new file. It never follows a link.
///
/// A private file is only for the user. With `overwrites`, an older file or link goes away first.
///
/// # Errors
///
/// If something is there already, or a folder with `overwrites`, or if the disk refuses.
pub fn open_exclusive(path: &Path, is_private: bool, overwrites: bool) -> io::Result<File> {
    if overwrites {
        match fs::symlink_metadata(path) {
            Ok(found) if found.is_dir() => {
                return Err(io::Error::new(
                    ErrorKind::IsADirectory,
                    format!("refusing to overwrite a directory: {}", path.display()),
                ));
            }
            Ok(_) => fs::remove_file(path)?,
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(if is_private { 0o600 } else { 0o666 })
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
}

/// Writes a text with [`open_exclusive`].
///
/// # Errors
///
/// Those of [`open_exclusive`], and if the disk refuses the text.
pub fn write_text_exclusive(
    path: &Path,
    text: &str,
    is_private: bool,
    overwrites: bool,
) -> io::Result<()> {
    open_exclusive(path, is_private, overwrites)?.write_all(text.as_bytes())
}

/// Only the last folder gets the mode. A folder that is there keeps its own.
fn make_dir(path: &Path, mode: u32) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    match DirBuilder::new().mode(mode).create(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        result => result,
    }
}
