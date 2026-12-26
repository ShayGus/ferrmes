//! The files that this program has open.

use std::{fs, os::fd::RawFd};

use nix::sys::stat::fstat;

use super::FileId;

/// The number of each open file, and what file it is. `None` if the system does not show the list.
pub(crate) fn own_files() -> Option<Vec<(RawFd, FileId)>> {
    let entries = ["/proc/self/fd", "/dev/fd"]
        .iter()
        .find_map(|folder| fs::read_dir(folder).ok())?;
    let files = entries.filter_map(|entry| {
        let number = entry.ok()?.file_name().to_str()?.parse().ok()?;
        // The path of the entry is no help on macOS: it can have the numbers of `/dev/fd` itself.
        Some((number, (&fstat(number).ok()?).into()))
    });
    Some(files.collect())
}
