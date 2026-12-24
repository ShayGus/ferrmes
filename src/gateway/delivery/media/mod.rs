//! The files that go between the agent and the chat apps: which files the agent names in its text, which of them may
//! leave this computer, and where the files of the user wait for the agent.

mod data_urls;
mod docker;
mod kinds;
mod logs;
mod paths;
mod policy;
mod remote;
mod store;
mod tags;
mod tools;

pub(in crate::gateway) use logs::Address;

use std::path::{Component, Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use crate::gateway::rules::{HermesError, Rule, live::Live, values::AnyText};

type Result<T> = std::result::Result<T, HermesError>;

pub(super) const RULES: [&[Rule]; 15] = [
    data_urls::RULES,
    docker::RULES,
    kinds::RULES,
    logs::RULES,
    paths::RULES,
    policy::RULES,
    remote::RULES,
    store::RULES,
    store::FOLDER_RULES[0],
    store::FOLDER_RULES[1],
    store::FOLDER_RULES[2],
    store::FOLDER_RULES[3],
    store::FOLDER_RULES[4],
    tags::RULES,
    tools::RULES,
];

/// `os.path.expanduser(path)`: `~` is the home of the user, and only Python knows the settings about it.
async fn with_home(any: &Live<'_>, path: String) -> Result<String> {
    if !path.starts_with('~') {
        return Ok(path);
    }
    let AnyText(path) = any.function("os.path:expanduser", [path]).await?;
    Ok(path)
}

/// The letters that `urllib.parse.quote` keeps.
const IN_ADDRESS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~')
    .remove(b'/');

/// The address of a file on this computer.
pub(in crate::gateway) fn file_address(path: &str) -> String {
    format!("file://{}", utf8_percent_encode(path, IN_ADDRESS))
}

/// The kinds of files that are pictures.
pub(in crate::gateway) const PICTURES: [&str; 5] = [".jpg", ".jpeg", ".png", ".webp", ".gif"];
/// The kinds of files that are videos.
pub(in crate::gateway) const VIDEOS: [&str; 6] = [".mp4", ".mov", ".avi", ".mkv", ".webm", ".3gp"];
/// The kinds of files that are sound.
pub(super) const AUDIO: [&str; 7] = [".ogg", ".opus", ".mp3", ".m2a", ".wav", ".m4a", ".flac"];

/// Whether an error says only that a path cannot be right.
fn is_bad_path(error: &HermesError) -> bool {
    error.is("builtins:ValueError") || error.is("builtins:RuntimeError") || error.has("errno")
}

/// Whether an error says that a part of Python is not installed.
pub(super) fn is_missing_module(error: &HermesError) -> bool {
    error.is("builtins:ModuleNotFoundError") || error.is("builtins:ImportError")
}

/// Whether there is a normal file with this path.
async fn is_file(any: &Live<'_>, path: &str) -> Result<bool> {
    let path = match with_home(any, path.to_owned()).await {
        Err(error) if is_bad_path(&error) => return Ok(false),
        path => path?,
    };
    if path.starts_with('/') {
        return Ok(Path::new(&path).is_file());
    }
    // Python can work in another folder.
    any.function("os.path:isfile", [path]).await
}

/// `os.path.splitext(path)[1].lower()`.
pub(in crate::gateway) fn ending(path: &str) -> String {
    let name = &path[path.rfind('/').map_or(0, |slash| slash + 1)..];
    let start = name.trim_start_matches('.');
    start
        .rfind('.')
        .map_or(String::new(), |dot| start[dot..].to_lowercase())
}

/// The path as `Path(path)` writes it, without `.` and double `/`.
fn tidy(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| *part != Component::CurDir)
        .collect()
}
