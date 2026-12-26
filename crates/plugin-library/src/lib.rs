//! The Python library that the plugins of Hermes import.
//!
//! The library has the module names of Hermes v1.0.8. `copy_library.py` copies its code from Hermes, and
//! `library/names.json` says for each name of Hermes: copied, own version, or missing. A missing name gives an error with
//! its full name. The program holds all files, so that no package of Hermes has to be on the disk.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use include_dir::{Dir, include_dir};
use sha2::{Digest, Sha256};

static LIBRARY: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/library");
/// The checksum of each file of the library.
const CHECKSUMS: &str = include_str!("../library.sha256");

/// The Python packages that Hermes v1.0.8 always installs and those that the copied code needs, in the format of `pip`,
/// with the versions of Hermes.
pub const REQUIREMENTS: &str = include_str!("../requirements.txt");

/// Puts the library into a folder below `parent`, and returns that folder. Python finds the library when the folder is
/// in `sys.path`, and has to import the module `ferrmes_library` first.
///
/// Each version of the library has a folder of its own. A folder that is there already is used again, and one that is
/// there is always complete.
///
/// # Errors
///
/// Returns the error of the file system when the files cannot be written.
pub fn unpack(parent: &Path) -> io::Result<PathBuf> {
    let version = base16ct::lower::encode_string(&Sha256::digest(CHECKSUMS));
    let folder = parent.join(version);
    if folder.is_dir() {
        return Ok(folder);
    }
    fs::create_dir_all(parent)?;
    let unfinished = tempfile::tempdir_in(parent)?;
    LIBRARY.extract(unfinished.path())?;
    match fs::rename(unfinished.path(), &folder) {
        // Another process was faster.
        Err(_) if folder.is_dir() => Ok(folder),
        Err(error) => Err(error),
        Ok(()) => {
            // The folder has its new name now, so there is nothing to delete.
            let _old_name = unfinished.keep();
            Ok(folder)
        }
    }
}
