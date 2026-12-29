//! The Python library that the plugins of Hermes import.
//!
//! The library has the module names of Hermes v1.0.8. `copy_library.py` copies its code from Hermes, and
//! `library/names.json` says for each name of Hermes: copied, own version, or missing. A missing name gives an error with
//! its full name. The program holds all files, so that no package of Hermes has to be on the disk.
//!
//! [`ProgramFolder`] says where the library is, and the Python that uses it.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use include_dir::{Dir, include_dir};
use sha2::{Digest, Sha256};

static LIBRARY: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/library");
/// The checksum of each file of the library.
const CHECKSUMS: &str = include_str!("../library.sha256");

/// The inventory of Hermes v1.0.8 module and symbol names (`library/names.json`).
pub const NAMES: &str = include_str!("../library/names.json");

/// The Python packages that Hermes v1.0.8 always installs and those that the copied code needs, in the format of `pip`,
/// with the versions of Hermes.
pub const REQUIREMENTS: &str = include_str!("../requirements.txt");

/// The same packages as a project of `uv`: the name and the text of each file. `pm` of Hermes looks for them at the root
/// of the [`ProgramFolder`], and solves the packages of the plugins together with them.
pub const PROJECT: [(&str, &str); 2] = [
    ("pyproject.toml", include_str!("../program/pyproject.toml")),
    ("uv.lock", include_str!("../program/uv.lock")),
];

/// The folder of ferrmes. It has the places that the container image of Hermes has in `/opt/hermes`: `plugins`,
/// `.venv/bin/python` and `.venv/bin/hermes`.
#[derive(Clone, Debug)]
pub struct ProgramFolder(PathBuf);

impl ProgramFolder {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self(root)
    }

    /// The folder that this program is in. Returns nothing for a program that is in no such folder.
    ///
    /// # Errors
    ///
    /// Returns the error of the system when it does not know where this program is.
    pub fn of_this_program() -> io::Result<Option<Self>> {
        // A link to the program can be anywhere.
        let program = env::current_exe()?.canonicalize()?;
        let root = program.ancestors().nth(3).map(PathBuf::from).map(Self);
        Ok(root.filter(|folder| program.parent() == Some(&folder.programs())))
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.0
    }

    /// The Python with the packages of [`REQUIREMENTS`].
    #[must_use]
    pub fn environment(&self) -> PathBuf {
        self.0.join(".venv")
    }

    #[must_use]
    pub fn programs(&self) -> PathBuf {
        self.environment().join("bin")
    }

    /// The program of Python, for `sys.executable`.
    #[must_use]
    pub fn python(&self) -> PathBuf {
        self.programs().join("python")
    }

    /// The program ferrmes. Its name is the one that plugins and people know from Hermes.
    #[must_use]
    pub fn hermes(&self) -> PathBuf {
        self.programs().join("hermes")
    }

    /// The plugins that come with the program.
    #[must_use]
    pub fn plugins(&self) -> PathBuf {
        self.0.join("plugins")
    }

    /// The folder with a folder for each version of the library, see [`unpack`].
    #[must_use]
    pub fn libraries(&self) -> PathBuf {
        self.0.join("library")
    }

    /// The library of this version of ferrmes. An older or newer ferrmes has another one.
    #[must_use]
    pub fn library(&self) -> PathBuf {
        self.libraries().join(version())
    }
}

fn version() -> String {
    base16ct::lower::encode_string(&Sha256::digest(CHECKSUMS))
}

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
    let folder = parent.join(version());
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
