//! One call of macOS that no library has in a safe form: a lock on a part of a file that belongs to the open file, and
//! not to the program. All other packages forbid `unsafe` code, so the call has a package of its own.

#![cfg(target_os = "macos")]

use std::{io, os::fd::RawFd};

/// Takes the lock in `range`, or ends it with `F_UNLCK`. It does not wait.
///
/// # Errors
///
/// `WouldBlock` if another open file has a lock on this part that does not go together with this one. Another error of
/// the system if the number is no open file, or if its disk has no such locks.
pub fn set_lock(file: RawFd, range: &libc::flock) -> io::Result<()> {
    #[expect(
        unsafe_code,
        reason = "the system only reads `range`, which lives through the call, and it checks the number of the file"
    )]
    let result = unsafe { libc::fcntl(file, libc::F_OFD_SETLK, range) };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs::File, io::ErrorKind, os::fd::AsRawFd};

    use super::*;

    fn part(kind: i16) -> libc::flock {
        libc::flock {
            l_start: 0x4000_0002,
            l_len: 510,
            l_pid: 0,
            l_type: kind,
            l_whence: 0,
        }
    }

    /// The lock of a program would do nothing between two open files of it, and a close would end it.
    #[test]
    fn the_lock_belongs_to_the_open_file() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("file");
        let [first, second] = [File::create(&path)?, File::create(&path)?];
        set_lock(first.as_raw_fd(), &part(libc::F_WRLCK))?;
        drop(File::open(&path)?);
        let refused = set_lock(second.as_raw_fd(), &part(libc::F_WRLCK));
        assert_eq!(
            refused.map_err(|error| error.kind()),
            Err(ErrorKind::WouldBlock)
        );
        set_lock(first.as_raw_fd(), &part(libc::F_UNLCK))?;
        set_lock(second.as_raw_fd(), &part(libc::F_WRLCK))
    }

    #[test]
    fn a_number_without_a_file_is_an_error() {
        let error = set_lock(-1, &part(libc::F_RDLCK)).map_err(|error| error.raw_os_error());
        assert_eq!(error, Err(Some(libc::EBADF)));
    }
}
