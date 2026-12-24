//! Reads and writes small files as Hermes does it.

use std::{
    fs::{self, Permissions},
    io::{self, ErrorKind, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::{Component, Path, PathBuf},
};

use rustix::io::Errno;
use serde::Serialize;
use serde_json::{Map, Value};
use tempfile::NamedTempFile;

use super::python::write_pretty_json;

const ONLY_OWNER: u32 = 0o600;

/// The JSON object in a file. `None` if there is no file, or if it holds something else. One place of it is
/// `gateway.lifecycle_ledger:_read_json` of Hermes.
pub fn read_object(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Replaces a JSON file, with the text that Hermes writes. It makes a missing folder.
pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    replace_file(path, |file| write_pretty_json(file, value))
}

/// The same for a file that only this user can read.
pub fn write_private_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    replace_private_file(path, |file| write_pretty_json(file, value))
}

/// Makes a folder and the ones above it, but never the home of a named profile. The user can delete or rename a
/// profile while a program still writes to it, and then it must not come back.
pub fn make_folder(path: &Path) -> io::Result<()> {
    let Some(home) = named_profile(path) else {
        return fs::create_dir_all(path);
    };
    if is_deleted(&home) || !home.exists() {
        let text = format!(
            "Named profile home does not exist: {}. Create the profile explicitly before using it.",
            home.display()
        );
        return Err(io::Error::new(ErrorKind::NotFound, text));
    }
    make_below(&home, path)
}

fn make_below(home: &Path, path: &Path) -> io::Result<()> {
    if path == home || path.is_dir() {
        return Ok(());
    }
    match (fs::create_dir(path), path.parent()) {
        (Err(error), Some(folder)) if error.kind() == ErrorKind::NotFound && folder != home => {
            make_below(home, folder)?;
            make_below(home, path)
        }
        // Another program was faster.
        (Err(error), _) if error.kind() == ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        (made, _) => made,
    }
}

/// The home of the named profile that has this path: `profiles/work` in a home of Hermes.
pub fn named_profile(path: &Path) -> Option<PathBuf> {
    let path = if path.components().any(|part| part == Component::ParentDir) {
        &resolve(path)
    } else {
        path
    };
    for home in path.ancestors() {
        let (name, folder) = (home.file_name()?, home.parent()?);
        let is_named = folder.ends_with("profiles") && !name.as_encoded_bytes().starts_with(b".");
        if is_named && folder.parent().is_some_and(is_hermes_home) {
            return Some(home.to_owned());
        }
        if name == ".hermes" {
            // This is a home itself. A folder above it can have the name `profiles` too.
            return None;
        }
    }
    None
}

fn is_hermes_home(path: &Path) -> bool {
    let files = ["config.yaml", ".env", "state.db"];
    path.ends_with(".hermes")
        || files.iter().any(|name| path.join(name).exists())
        || path.join("profiles/.deleted").is_dir()
}

/// Whether the user deleted or renamed the profile with this home. Hermes leaves a note about it.
pub fn is_deleted(home: &Path) -> bool {
    let note = |name| home.with_file_name(".deleted").join(name).exists();
    home.file_name().is_some_and(note)
}

/// The path without links, `.` and `..`. The last parts do not have to exist.
pub fn resolve(path: &Path) -> PathBuf {
    // Linux gives up after as many links.
    const MOST_LINKS: usize = 40;
    resolve_with(path, MOST_LINKS)
}

fn resolve_with(path: &Path, links: usize) -> PathBuf {
    let mut real = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                real.pop();
            }
            Component::CurDir => {}
            part => {
                real.push(part);
                if let Ok(target) = fs::canonicalize(&real) {
                    real = target;
                } else if links > 0
                    && let Ok(target) = fs::read_link(&real)
                {
                    // The link leads to a file that does not exist yet.
                    real.pop();
                    real = resolve_with(&real.join(target), links - 1);
                }
            }
        }
    }
    real
}

/// Replaces a file in one step, so that a reader never sees a part of it.
///
/// The file keeps its rights. The folder and the settings of the user give the rights of a new one.
pub fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, 0o666, |file| {
        if let Ok(old) = fs::metadata(path) {
            keep_owner(file, &old);
            file.as_file().set_permissions(old.permissions())?;
        }
        write(file)
    })
}

/// The same for a file that only this user can read.
pub fn replace_private_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, ONLY_OWNER, |file| {
        if let Ok(old) = fs::metadata(path) {
            keep_owner(file, &old);
        }
        write(file)
    })
}

/// Only root can give a file to another user. As in Hermes, it is no problem if it does not work.
fn keep_owner(file: &NamedTempFile, old: &fs::Metadata) {
    chown(file.path(), Some(old.uid()), Some(old.gid())).ok();
}

fn replace_file_with(
    path: &Path,
    mode: u32,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    // A link stays, and its file gets the new content.
    let link = fs::canonicalize(path).ok().filter(|_| path.is_symlink());
    let path = link.as_deref().unwrap_or(path);
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::Builder::new()
        .permissions(Permissions::from_mode(mode))
        .tempfile_in(folder)?;
    write(&mut file)?;
    file.flush()?;
    file.as_file().sync_all()?;
    match file.persist(path) {
        Ok(_) => Ok(()),
        // A container can hold the file itself, and then only its content can change.
        Err(problem)
            if [Errno::BUSY, Errno::XDEV]
                .map(io::Error::from)
                .iter()
                .any(|kind| kind.raw_os_error() == problem.error.raw_os_error()) =>
        {
            fs::copy(problem.file.path(), path)?;
            Ok(())
        }
        Err(problem) => Err(problem.error),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_write_never_brings_a_deleted_profile_back() {
        let folder = TempDir::new().unwrap();
        let root = folder.path().join(".hermes");
        let home = root.join("profiles/work");
        fs::create_dir_all(&home).unwrap();
        let file = home.join("platforms/pairing/a.json");
        write_json(&file, &1).unwrap();
        fs::remove_dir_all(&home).unwrap();
        assert_eq!(
            write_json(&file, &1).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        assert!(!home.exists());
        // The home itself is no named profile, and neither is a folder that only has the name.
        write_json(&root.join("platforms/a.json"), &1).unwrap();
        write_json(&folder.path().join("profiles/work/a.json"), &1).unwrap();
    }

    #[test]
    fn a_path_through_a_link_has_one_real_form() {
        let folder = TempDir::new().unwrap();
        let real = fs::canonicalize(folder.path()).unwrap();
        fs::create_dir(real.join("a")).unwrap();
        std::os::unix::fs::symlink(real.join("a"), real.join("b")).unwrap();
        assert_eq!(resolve(&real.join("b/x/../y")), real.join("a/y"));
    }

    /// Hermes has a test for this too, but it watches `os.open` of Python.
    #[test]
    fn a_private_file_is_private_before_it_has_any_text() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("keys.json");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        for _ in 0..2 {
            replace_private_file(&path, |file| {
                assert_eq!(file.path().parent(), Some(folder.path()));
                assert_eq!(mode(file.path()), 0o600);
                file.write_all(b"secret")
            })
            .unwrap();
            assert_eq!(mode(&path), 0o600);
            // Also a file that everybody could read before.
            fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        }
    }
}
