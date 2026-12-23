//! Folders of a home that got a new name. It is `get_hermes_dir` of `hermes_constants.py`.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

/// The folder with the old name if it has content, else the one with the new name.
pub(super) fn folder(home: &Path, new: &str, old: &str) -> PathBuf {
    let old = home.join(old);
    if has_content(&old) {
        old
    } else {
        home.join(new)
    }
}

/// A folder that nobody can look into counts as full, so that old data never gets lost. The end of a link counts, and
/// not the link itself.
fn has_content(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(found) if found.is_dir() => {
            fs::read_dir(path).map_or(true, |mut files| files.next().is_some())
        }
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

/// `os.path.abspath`: the path without `.` and `..`, and without a look at the disk. `None` is a path that is not
/// complete, because only the Python program knows its folder.
pub(super) fn absolute(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            part => clean.push(part),
        }
    }
    Some(clean)
}
