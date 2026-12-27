//! The files that this program has open.

use std::{
    ffi::OsString,
    fs::{self, DirEntry},
    io,
    os::fd::RawFd,
};

use nix::sys::stat::fstat;

use super::FileId;

/// The number of each open file, and what file it is. `None` if the system does not show the list.
pub(crate) fn own_files() -> Option<Vec<(RawFd, FileId)>> {
    let numbers = ["/proc/self/fd", "/dev/fd"]
        .iter()
        .find_map(|folder| fs::read_dir(folder).and_then(numbers).ok())?;
    let files = numbers.into_iter().filter_map(|number| {
        // The path of the entry is no help on macOS: it can have the numbers of `/dev/fd` itself. An error means that
        // somebody closed the file in the meantime.
        Some((number, (&fstat(number).ok()?).into()))
    });
    Some(files.collect())
}

/// A part of the list is an error: a file that is not in it looks closed, and then the locks of `SQLite` can get lost.
fn numbers(entries: impl IntoIterator<Item = io::Result<DirEntry>>) -> io::Result<Vec<RawFd>> {
    let names: Vec<_> = entries
        .into_iter()
        .map(|entry| Ok(entry?.file_name()))
        .collect::<io::Result<_>>()?;
    let number = |name: &OsString| name.to_str()?.parse().ok();
    Ok(names.iter().filter_map(number).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `own_descriptors` in `persistence/sqlite/_state/lockguard.py` of Hermes: `os.listdir` gives the complete list or an
    /// error.
    #[test]
    fn a_list_that_stops_in_the_middle_is_no_list() {
        let entries = || fs::read_dir("/dev/fd").unwrap();
        assert_ne!(numbers(entries()).unwrap(), [0; 0]);
        let broken = entries().chain([Err(io::Error::from(io::ErrorKind::Other))]);
        assert!(numbers(broken).is_err());
    }
}
