//! Keeps the database away from other users of the computer.

use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

#[cfg(target_os = "linux")]
use std::{
    fs::Permissions,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::fs::PermissionsExt,
    },
};

#[cfg(not(target_os = "linux"))]
use rustix::fs::{AtFlags, CWD, chmodat};
#[cfg(target_os = "linux")]
use rustix::fs::{FileType, OFlags, fstat, open};
use rustix::{fs::Mode, io::Errno, process::geteuid};
#[cfg(target_os = "linux")]
use tracing::debug;

use crate::StoreError;
#[cfg(target_os = "linux")]
use crate::hermes_format::{LOG as HERMES_LOG, show_path};

use super::{LOG, SHARED_MEMORY, beside};

/// Only the owner can read and change the file.
const OWNER_ONLY: u32 = 0o600;

/// Makes the file if it is missing, and takes the rights of other users away from it and from the files beside it.
pub(crate) fn make_private(path: &Path) -> Result<(), StoreError> {
    create_if_missing(path).map_err(|source| file_error(path, source))?;
    restrict_all(path)
}

/// Takes the rights of other users away from the file and from the files beside it.
pub(crate) fn restrict_all(path: &Path) -> Result<(), StoreError> {
    // The owner can keep the database on another disk.
    if !is_link_of_owner(path) {
        restrict(path).map_err(|source| file_error(path, source))?;
    }
    for suffix in [LOG, SHARED_MEMORY] {
        let side_file = beside(path, suffix);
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

/// Refuses a link that somebody else can have put here as a trap. This must come before [`resolved`](super::resolved) hides
/// the link.
pub(crate) fn refuse_planted_link(path: &Path) -> Result<(), StoreError> {
    let is_link = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink());
    if is_link && !is_link_of_owner(path) {
        return Err(file_error(path, Errno::LOOP.into()));
    }
    Ok(())
}

/// This user made the link and owns the file behind it.
fn is_link_of_owner(path: &Path) -> bool {
    let owner = geteuid().as_raw();
    fs::symlink_metadata(path).is_ok_and(|link| {
        link.is_symlink()
            && fs::metadata(path).is_ok_and(|target| owns_both(owner, link.uid(), target.uid()))
    })
}

fn owns_both(owner: u32, link: u32, target: u32) -> bool {
    link == owner && target == owner
}

/// Takes the rights of other users away from a file. A missing file is fine. A link is refused, because somebody else
/// can use it as a trap.
#[cfg(target_os = "linux")]
fn restrict(path: &Path) -> io::Result<()> {
    let fd = match open(
        path,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    restrict_pinned(&fd, path)
}

/// Changes rights through the pinned file so a replaced path cannot redirect the change.
#[cfg(target_os = "linux")]
fn restrict_pinned(fd: &OwnedFd, path: &Path) -> io::Result<()> {
    match FileType::from_raw_mode(fstat(fd)?.st_mode) {
        FileType::Symlink => Err(Errno::LOOP.into()),
        FileType::RegularFile => {
            match fs::set_permissions(
                format!("/proc/self/fd/{}", fd.as_raw_fd()),
                Permissions::from_mode(OWNER_ONLY),
            ) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    debug!(target: HERMES_LOG, "state db: /proc unavailable; not tightening {}", show_path(path));
                    Ok(())
                }
                result => result,
            }
        }
        _ => Ok(()),
    }
}

/// Takes the rights of other users away from a file. A missing file is fine. A link is refused, because somebody else
/// can use it as a trap.
#[cfg(not(target_os = "linux"))]
fn restrict(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if metadata.is_symlink() {
        return Err(Errno::LOOP.into());
    }
    if metadata.is_file() {
        chmodat(
            CWD,
            path,
            Mode::RUSR | Mode::WUSR,
            AtFlags::SYMLINK_NOFOLLOW,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::symlink;
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    use super::*;

    #[test]
    fn both_ends_of_an_owner_link_must_belong_to_the_user() {
        for (link, target, allowed) in [(7, 7, true), (8, 7, false), (7, 8, false)] {
            assert_eq!(owns_both(7, link, target), allowed);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_a_pinned_path_cannot_change_the_link_target() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let original = home.path().join("original");
        let target = home.path().join("target");
        fs::write(&path, "original")?;
        fs::write(&target, "unrelated")?;
        for file in [&path, &target] {
            fs::set_permissions(file, fs::Permissions::from_mode(0o666))?;
        }
        let fd = open(
            &path,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        fs::rename(&path, &original)?;
        symlink(&target, &path)?;
        restrict_pinned(&fd, &path)?;
        assert_eq!(
            fs::metadata(&original)?.permissions().mode() & 0o777,
            OWNER_ONLY
        );
        assert_eq!(fs::metadata(&target)?.permissions().mode() & 0o777, 0o666);
        assert!(restrict(&path).is_err());
        Ok(())
    }

    #[test]
    fn only_a_normal_file_gets_new_rights() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        assert!(create_if_missing(&home.path().join("missing/state.db")).is_err());
        restrict(&home.path().join("missing"))?;
        fs::set_permissions(home.path(), Permissions::from_mode(0o750))?;
        restrict(home.path())?;
        assert_eq!(home.path().metadata()?.permissions().mode() & 0o777, 0o750);
        assert!(restrict(&home.path().join("a".repeat(300))).is_err());
        // Nobody can change the rights of this file.
        #[cfg(target_os = "linux")]
        assert!(restrict(Path::new("/proc/self/status")).is_err());
        Ok(())
    }
}
