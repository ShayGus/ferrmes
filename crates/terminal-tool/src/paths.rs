//! Paths as `os.path` of Python handles them.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use ferrmes_types::str_repr;
use nix::unistd::User;
use rustix::fs::{Access, access};

use crate::loggers;

/// `os.path.expanduser`: `~` is the home folder of the user, and `~name` the one of another account.
pub(crate) fn expand_user(path: &str, home: Option<&Path>) -> PathBuf {
    let Some(after) = path.strip_prefix('~') else {
        return PathBuf::from(path);
    };
    let (name, rest) = after.split_at(after.find('/').unwrap_or(after.len()));
    let account = || User::from_name(name).ok().flatten().map(|user| user.dir);
    let home = if name.is_empty() {
        home.map(Path::to_owned)
    } else {
        account()
    };
    let Some(home) = home else {
        return PathBuf::from(path);
    };
    let mut full = OsString::from(home.as_os_str().to_string_lossy().trim_end_matches('/'));
    full.push(rest);
    if full.is_empty() {
        full.push("/");
    }
    PathBuf::from(full)
}

/// `os.path.expandvars`: `$NAME` and `${NAME}`. A name without a value stays as it is written.
pub(crate) fn expand_variables(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        result.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (name, length) = if let Some(body) = after.strip_prefix('{') {
            match body.find('}') {
                Some(end) => (&body[..end], end + 2),
                None => ("", 0),
            }
        } else {
            let end = after
                .find(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'))
                .unwrap_or(after.len());
            (&after[..end], end)
        };
        match variable(name).filter(|_| length > 0) {
            Some(value) => result.push_str(&value),
            None => result.push_str(&rest[at..=at + length]),
        }
        rest = &after[length..];
    }
    result.push_str(rest);
    result
}

/// The start of the path. Two slashes are not the same as one for Python, and three are.
fn root(path: &Path) -> &'static str {
    let text = path.as_os_str().as_encoded_bytes();
    match text {
        [b'/', b'/', b'/', ..] => "/",
        [b'/', b'/', ..] => "//",
        [b'/', ..] => "/",
        _ => "",
    }
}

/// `str(Path(text))`: without `.`, double slashes and a slash at the end. A `..` stays.
pub(crate) fn tidy(path: &Path) -> PathBuf {
    let mut result = PathBuf::from(root(path));
    let parts = path.components();
    result.extend(parts.filter(|part| matches!(part, Component::Normal(_) | Component::ParentDir)));
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    result
}

/// `os.path.normpath`: without `.`, `..` and double slashes. It does not look at the disk.
pub(crate) fn normal(path: &Path) -> PathBuf {
    let mut result = PathBuf::from(root(path));
    for part in path.components() {
        match part {
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                let can_go_up =
                    matches!(result.components().next_back(), Some(Component::Normal(_)));
                if can_go_up {
                    result.pop();
                } else if !result.has_root() {
                    result.push("..");
                }
            }
            Component::Normal(name) => result.push(name),
        }
    }
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    result
}

/// `os.path.abspath`.
pub(crate) fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return normal(path);
    }
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    normal(&here.join(path))
}

/// `os.path.realpath`: the path without links. A part that does not exist stays in the path.
pub(crate) fn real(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    let mut waiting: Vec<OsString> = Vec::new();
    let mut result = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    };
    let push_parts = |waiting: &mut Vec<OsString>, path: &Path| {
        let parts: Vec<OsString> = path
            .components()
            .map(|part| part.as_os_str().to_owned())
            .collect();
        waiting.extend(parts.into_iter().rev());
    };
    push_parts(&mut waiting, path);
    // The kernel follows 40 links too. Links that lead in a circle stay in the path.
    let mut links_left = 40;
    while let Some(part) = waiting.pop() {
        if part == *"/" {
            result = PathBuf::from("/");
        } else if part == *".." {
            result.pop();
        } else if part != *"." {
            let next = result.join(&part);
            match fs::read_link(&next) {
                Ok(target) if links_left > 0 => {
                    links_left -= 1;
                    push_parts(&mut waiting, &target);
                }
                _ => result = next,
            }
        }
    }
    result
}

/// Whether this program can change into the folder. A folder of another user can exist and still refuse.
pub(crate) fn can_enter(path: &Path) -> bool {
    path.is_dir() && access(path, Access::EXEC_OK).is_ok()
}

/// The folder, or its nearest parent that this program can enter, or the temporary folder of the system.
pub(crate) fn nearest_usable(path: &Path, temporary: &Path) -> PathBuf {
    if !path.as_os_str().is_empty() && can_enter(path) {
        return path.to_owned();
    }
    if path.is_dir() {
        tracing::warn!(
            target: loggers::LOCAL,
            "Configured terminal cwd {} exists but is not accessible to this user (uid={}) — falling back to the \
             nearest usable directory. If this is a gateway/cron process, check for root-owned paths leaking into \
             terminal.cwd / TERMINAL_CWD (#65583).",
            str_repr(path.to_string_lossy().as_ref()),
            rustix::process::getuid().as_raw()
        );
    }
    path.ancestors()
        .skip(1)
        .find(|parent| !parent.as_os_str().is_empty() && can_enter(parent))
        .map_or_else(|| temporary.to_owned(), Path::to_owned)
}

/// The entries of a list such as `PATH`, without the empty ones. A shell reads an empty entry as the current folder.
pub(crate) fn entries(list: &OsStr) -> Vec<PathBuf> {
    std::env::split_paths(list)
        .filter(|entry| !entry.as_os_str().is_empty())
        .collect()
}

/// The entries as one list, each of them once.
pub(crate) fn join_once<'a>(entries: impl IntoIterator<Item = &'a Path>) -> OsString {
    let mut seen: Vec<&Path> = Vec::new();
    let mut result = OsString::new();
    for entry in entries {
        // `Path` sees `/a` and `/a/` as the same. Python compares the texts.
        if seen
            .iter()
            .any(|known| known.as_os_str() == entry.as_os_str())
        {
            continue;
        }
        if !seen.is_empty() {
            result.push(":");
        }
        result.push(entry);
        seen.push(entry);
    }
    result
}

/// Whether this program can run the file.
pub(crate) fn can_run(path: &Path) -> bool {
    path.is_file() && access(path, Access::EXEC_OK).is_ok()
}
