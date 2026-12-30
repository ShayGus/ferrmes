//! Makes the folder in which ferrmes runs. See [`ProgramFolder`] for its places.
//!
//! Its Python is the one of [python-build-standalone](https://github.com/astral-sh/python-build-standalone), which works
//! in each folder. `uv` gets it and the packages. Nothing in the folder names the place where it was made, so the folder
//! can move, and nothing writes to it when ferrmes runs.

use std::{
    ffi::OsStr,
    fs::{self, File, Permissions},
    io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use ferrmes_plugin_library::{PROJECT, ProgramFolder, REQUIREMENTS, unpack};
use sha2::{Digest, Sha256};

/// The version for which `crates/python-sys` is built. A module of Python in C works only with its own version.
const PYTHON: &str = "3.14.9";
/// The file that says what the environment was made of. It comes last, so an environment without it is not complete.
const MADE_OF: &str = "made-of.sha256";
/// Starts the `python` beside a script. The first line of `pip` and `uv` has the full path of Python, and the folder can
/// move. `uv venv --relocatable` writes the same lines.
const SCRIPT_START: &str = r#"#!/bin/sh
'''exec' "$(dirname -- "$(realpath -- "$0")")"/python "$0" "$@"
' '''
"#;

#[derive(Debug, thiserror::Error)]
pub enum MakeError {
    #[error("{path}: {source}", path = path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("{0} has other files. Name a new folder, or one that this program made")]
    HasOtherFiles(PathBuf),
    #[error("cannot run {program}: {source}")]
    Start { program: String, source: io::Error },
    #[error("{program} failed: {said}")]
    Failed { program: String, said: String },
    /// On macOS, libpython has its own path inside, and each program that uses it has this path too. Nobody wrote and
    /// tested the step that changes both.
    #[error("the folder of ferrmes can be made only on Linux so far")]
    OnlyLinux,
}

/// The programs that go into the folder.
#[derive(Clone, Copy, Debug)]
pub struct Programs<'a> {
    pub ferrmes: &'a Path,
    /// `src/bin/ferrmes-python.rs`: a Python with the SQLite of ferrmes.
    pub python: &'a Path,
}

/// Makes the folder, or brings a folder of an older ferrmes up to date. It uses the environment again when its Python and
/// its packages are the same, and removes the library of the older ferrmes. Two calls at the same time wait for each other.
///
/// # Errors
///
/// Returns an error when a file cannot be written, when `uv` fails, and when the folder has files that are not from here.
pub fn make(root: &Path, programs: Programs<'_>) -> Result<ProgramFolder, MakeError> {
    if !cfg!(target_os = "linux") {
        return Err(MakeError::OnlyLinux);
    }
    fs::create_dir_all(root).map_err(at(root))?;
    let root = root.canonicalize().map_err(at(root))?;
    let folder = ProgramFolder::new(root.clone());
    let lock = root.join(".lock");
    let is_new = fs::read_dir(&root).map_err(at(&root))?.next().is_none();
    if !is_new && !lock.exists() {
        return Err(MakeError::HasOtherFiles(root));
    }
    let locked = File::create(&lock).map_err(at(&lock))?;
    locked.lock().map_err(at(&lock))?;

    let made_of = folder.environment().join(MADE_OF);
    let wanted = base16ct::lower::encode_string(&Sha256::digest([PYTHON, REQUIREMENTS].concat()));
    if fs::read_to_string(&made_of).ok().as_deref() != Some(&wanted) {
        make_environment(&folder)?;
        fs::write(&made_of, wanted).map_err(at(&made_of))?;
    }
    // Python has to be there for the library.
    put_program(programs.python, &folder.python())?;
    for (name, text) in PROJECT {
        put_text(text, &folder.root().join(name))?;
    }
    put_library(&folder)?;
    put_program(programs.ferrmes, &folder.hermes())?;
    let plugins = folder.plugins();
    fs::create_dir_all(&plugins).map_err(at(&plugins))?;
    Ok(folder)
}

/// Copies Python and installs the packages.
fn make_environment(folder: &ProgramFolder) -> Result<(), MakeError> {
    let environment = folder.environment();
    if environment.exists() {
        fs::remove_dir_all(&environment).map_err(at(&environment))?;
    }
    let found =
        uv(&["python", "find", "--managed-python", "--no-project", PYTHON]).or_else(|_| {
            uv(&["python", "install", "--no-bin", PYTHON])?;
            uv(&["python", "find", "--managed-python", "--no-project", PYTHON])
        })?;
    // `<Python>/bin/python3.14`. The path can go through a link that `uv` keeps for the newest version.
    let found = Path::new(found.trim());
    let found = found.canonicalize().map_err(at(found))?;
    let python = found.ancestors().nth(2).unwrap_or(&found);
    copy(python, &environment)?;

    let standard_library = environment.join("lib/python3.14");
    // It tells `pip` and `uv` that a package manager owns this Python. Here, the plugins can install packages.
    let owner = standard_library.join("EXTERNALLY-MANAGED");
    fs::remove_file(&owner).map_err(at(&owner))?;
    let requirements = environment.join("requirements.txt");
    fs::write(&requirements, REQUIREMENTS).map_err(at(&requirements))?;
    let python = folder.programs().join("python3.14");
    uv(&[
        OsStr::new("pip"),
        "install".as_ref(),
        "--python".as_ref(),
        python.as_os_str(),
        "--requirements".as_ref(),
        requirements.as_os_str(),
    ])?;
    make_bytecode(folder, &standard_library)?;
    make_scripts_movable(folder)?;
    // This program of Python has a SQLite of its own.
    for name in ["python", "python3", "python3.14"] {
        let path = folder.programs().join(name);
        fs::remove_file(&path).map_err(at(&path))?;
        if name != "python" {
            symlink("python", &path).map_err(at(&path))?;
        }
    }
    Ok(())
}

/// Python cannot write its bytecode later when the folder is read-only, and would read each source file again. The
/// bytecode has no times of files, because a copy of the folder can change them.
fn make_bytecode(folder: &ProgramFolder, sources: &Path) -> Result<(), MakeError> {
    let python = folder.programs().join("python3.14");
    // Its result does not count: some packages have files for other versions of Python, and it fails for those.
    Command::new(&python)
        .args(["-I", "-S", "-m", "compileall", "-q", "-j", "0"])
        .args(["--invalidation-mode", "unchecked-hash"])
        .arg(sources)
        .output()
        .map(drop)
        .map_err(|source| MakeError::Start {
            program: python.display().to_string(),
            source,
        })
}

/// Gives each script of a package a first line without the full path of Python.
fn make_scripts_movable(folder: &ProgramFolder) -> Result<(), MakeError> {
    let programs = folder.programs();
    for entry in fs::read_dir(&programs).map_err(at(&programs))? {
        let path = entry.map_err(at(&programs))?.path();
        let content = fs::read(&path).map_err(at(&path))?;
        let start = [b"#!", programs.as_os_str().as_encoded_bytes(), b"/python"].concat();
        if !content.starts_with(&start) {
            continue;
        }
        let rest = content.splitn(2, |byte| *byte == b'\n').nth(1);
        let script = [SCRIPT_START.as_bytes(), rest.unwrap_or_default()].concat();
        fs::write(&path, script).map_err(at(&path))?;
    }
    Ok(())
}

/// Puts the library of this ferrmes beside Python, and lets each process with this Python find it.
fn put_library(folder: &ProgramFolder) -> Result<(), MakeError> {
    let (libraries, wanted) = (folder.libraries(), folder.library());
    if !wanted.is_dir() {
        // A process with the older library can still run. Its folder is gone then, and its program too.
        if libraries.exists() {
            fs::remove_dir_all(&libraries).map_err(at(&libraries))?;
        }
        unpack(&libraries).map_err(at(&libraries))?;
        make_bytecode(folder, &wanted)?;
    }
    // Python reads this file at each start: first a path from its own folder, then an import. Without the import, a name
    // of Hermes that is missing gives no clear error.
    let path = folder
        .environment()
        .join("lib/python3.14/site-packages/ferrmes.pth");
    let version = wanted.file_name().unwrap_or_default().to_string_lossy();
    let text = format!(
        "../../../../library/{version}\nimport ferrmes_library; import ferrmes_dependency_runtime; \
         ferrmes_dependency_runtime.boot_separate_python()\n"
    );
    put_text(&text, &path)
}

/// A process that starts now reads the old file or the new one, and never a half.
fn put_text(text: &str, path: &Path) -> Result<(), MakeError> {
    let new = path.with_extension("new");
    fs::write(&new, text).map_err(at(&new))?;
    fs::rename(&new, path).map_err(at(path))
}

/// Puts a program in its place. A process that runs the older one keeps it.
fn put_program(from: &Path, to: &Path) -> Result<(), MakeError> {
    let new = to.with_extension("new");
    if new.exists() {
        fs::remove_file(&new).map_err(at(&new))?;
    }
    // `hard_link` would make another symbolic link of one, and Python finds its files from the end of that.
    let from = from.canonicalize().map_err(at(from))?;
    // A link needs no time and no space. It works only on the same disk.
    if fs::hard_link(&from, &new).is_err() {
        fs::copy(&from, &new).map_err(at(&from))?;
    }
    fs::set_permissions(&new, Permissions::from_mode(0o755)).map_err(at(&new))?;
    fs::rename(&new, to).map_err(at(to))?;
    // When both names are links to one file already, `rename` does nothing and has no error.
    match fs::remove_file(&new) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(at(&new)(error)),
        _ => Ok(()),
    }
}

/// Copies a folder of Python without its bytecode.
fn copy(from: &Path, to: &Path) -> Result<(), MakeError> {
    fs::create_dir_all(to).map_err(at(to))?;
    for entry in fs::read_dir(from).map_err(at(from))? {
        let entry = entry.map_err(at(from))?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(at(&from))?;
        if kind.is_symlink() {
            let target = fs::read_link(&from).map_err(at(&from))?;
            symlink(target, &to).map_err(at(&to))?;
        } else if kind.is_file() {
            fs::copy(&from, &to).map_err(at(&from))?;
        } else if entry.file_name() != "__pycache__" {
            copy(&from, &to)?;
        }
    }
    Ok(())
}

fn uv(arguments: &[impl AsRef<OsStr>]) -> Result<String, MakeError> {
    let output = Command::new("uv")
        .arg("--no-config")
        .args(arguments)
        .output()
        .map_err(|source| MakeError::Start {
            program: "uv, see https://docs.astral.sh/uv".into(),
            source,
        })?;
    if !output.status.success() {
        return Err(MakeError::Failed {
            program: "uv".into(),
            said: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> MakeError {
    let path = path.to_owned();
    |source| MakeError::File { path, source }
}
