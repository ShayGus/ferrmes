//! Small steps with files that several parts of the timed jobs need.

use std::{
    fs, io,
    path::{Component, Path},
};

use ferrmes_access::access::ask::Done;
use ferrmes_base::{
    files,
    rules::{HermesError, live::Live, values::HermesPath},
};
use serde_json::Value;

/// The error of a step with a file, as Python has it.
pub fn os<T>(result: io::Result<T>) -> Done<T> {
    result.map_err(|error| HermesError::os(&error))
}

/// The same with the name of the file.
pub fn os_at<T>(result: io::Result<T>, path: &Path) -> Done<T> {
    result.map_err(|error| HermesError::os(&error).with("filename", path.to_string_lossy()))
}

/// `_ensure_cron_dir(folder)`: a folder of a profile that the user deleted must not come back.
pub fn make_folder(folder: &Path) -> Done<()> {
    let is_of_profile = |path: &Path| {
        path.components()
            .any(|part| part == Component::Normal("profiles".as_ref()))
    };
    let made = if is_of_profile(folder) || is_of_profile(&files::resolve(folder)) {
        match fs::create_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() => Ok(()),
            made => made,
        }
    } else {
        fs::create_dir_all(folder)
    };
    os_at(made, folder)
}

/// `path.read_text(encoding="utf-8-sig")`.
pub fn read_text(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// `path.unlink(missing_ok=True)`.
pub fn remove(path: &Path) -> Done<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => os_at(removed, path),
    }
}

/// Gives a folder or a file the rights of the home of Hermes.
pub async fn secure(near: &Live<'_>, path: &Path, is_folder: bool) -> Done<()> {
    let name = if is_folder {
        "cron.jobs:_secure_dir"
    } else {
        "cron.jobs:_secure_file"
    };
    let path = HermesPath {
        path: path.to_owned(),
    };
    near.function::<Value>(name, [path]).await.map(drop)
}
