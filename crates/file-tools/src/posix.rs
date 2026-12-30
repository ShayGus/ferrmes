//! Paths as text, with the rules of `os.path` of Python.
//!
//! The answers, the refusals and the keys of the ledger have the text of a path, so the rules decide what the model sees.
//! A name that is not UTF-8 is a text of [`crate::python::decode`].

use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use ferrmes_tools::ToolError;

use crate::python::{decode, encode, encode_error};

/// The error of Python for a path that no call of the system can take.
#[derive(Clone, Debug)]
pub(crate) struct PathError {
    kind: &'static str,
    text: String,
}

impl PathError {
    /// Python encodes the whole text first. `zero` is what it says about a zero byte.
    pub(crate) fn check(text: &str, zero: &str) -> Result<(), Self> {
        if let Some(text) = encode_error(text) {
            return Err(Self {
                kind: "UnicodeEncodeError",
                text,
            });
        }
        if text.contains('\0') {
            return Err(Self {
                kind: "ValueError",
                text: zero.to_owned(),
            });
        }
        Ok(())
    }
}

impl std::fmt::Display for PathError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.text)
    }
}

impl From<PathError> for String {
    fn from(error: PathError) -> Self {
        error.text
    }
}

impl From<PathError> for ToolError {
    fn from(error: PathError) -> Self {
        Self::execution(error.kind, error.text)
    }
}

/// The path for a call of the system.
pub(crate) fn os(path: &str) -> PathBuf {
    PathBuf::from(OsString::from_vec(encode(path)))
}

pub(crate) fn text(path: &Path) -> String {
    decode(path.as_os_str().as_bytes())
}

pub(crate) fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
}

/// `os.path.join`
pub(crate) fn join(base: &str, path: &str) -> String {
    if is_absolute(path) || base.is_empty() {
        path.to_owned()
    } else if base.ends_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

/// `os.path.split`
pub(crate) fn split(path: &str) -> (&str, &str) {
    let (head, tail) = path.split_at(path.rfind('/').map_or(0, |at| at + 1));
    let parent = head.trim_end_matches('/');
    (if parent.is_empty() { head } else { parent }, tail)
}

/// `os.path.dirname`
pub(crate) fn parent(path: &str) -> &str {
    split(path).0
}

/// `os.path.basename`
pub(crate) fn name(path: &str) -> &str {
    split(path).1
}

/// `os.path.splitext(name)` for a name without a folder. The dots at the start of a hidden file do not count.
pub(crate) fn split_extension(name: &str) -> (&str, &str) {
    let dots = name.len() - name.trim_start_matches('.').len();
    name.split_at(name[dots..].rfind('.').map_or(name.len(), |dot| dots + dot))
}

/// `os.path.splitext(path)[1].lower()`
pub(crate) fn extension(path: &str) -> String {
    split_extension(name(path)).1.to_lowercase()
}

/// `os.path.normpath`: without `.`, `..` and double slashes, and without a look at the disk. Two slashes at the start stay.
pub(crate) fn normal(path: &str) -> String {
    let root = match path.len() - path.trim_start_matches('/').len() {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if !root.is_empty() => {}
            _ => parts.push(part),
        }
    }
    let normal = format!("{root}{}", parts.join("/"));
    if normal.is_empty() {
        ".".to_owned()
    } else {
        normal
    }
}

/// `os.path.realpath`: follows each link. A part that does not exist, or a link in a circle, stays as it is.
///
/// `path` is absolute. `fs::canonicalize` cannot do this, because the file that a tool writes is often a new one.
///
/// # Errors
///
/// The error of `os.lstat` for the first part that no file can have as its name.
pub(crate) fn try_real(path: &str) -> Result<String, PathError> {
    enum Step {
        Name(String),
        /// All names of the target of this link were followed.
        LinkIsDone(String),
    }
    let steps = |path: &str| -> Vec<Step> {
        path.split('/')
            .rev()
            .map(|name| Step::Name(name.to_owned()))
            .collect()
    };
    let mut rest = steps(path);
    let mut found = "/".to_owned();
    let mut links: HashMap<String, Option<String>> = HashMap::new();
    while let Some(step) = rest.pop() {
        let name = match step {
            Step::Name(name) => name,
            Step::LinkIsDone(link) => {
                links.insert(link, Some(found.clone()));
                continue;
            }
        };
        match name.as_str() {
            "" | "." => continue,
            ".." => {
                found.truncate(parent(&found).len());
                continue;
            }
            _ => {}
        }
        let next = join(&found, &name);
        PathError::check(&next, "lstat: embedded null character in path")?;
        let Ok(target) = fs::read_link(os(&next)) else {
            found = next;
            continue;
        };
        if let Some(known) = links.get(&next) {
            found = known.clone().unwrap_or(next);
            continue;
        }
        let target = text(&target);
        if is_absolute(&target) {
            "/".clone_into(&mut found);
        }
        links.insert(next.clone(), None);
        rest.push(Step::LinkIsDone(next));
        rest.extend(steps(&target));
    }
    Ok(found)
}

/// [`try_real`], or `path` itself if no file can have that name.
pub(crate) fn real(path: &str) -> String {
    try_real(path).unwrap_or_else(|_| path.to_owned())
}

/// `resolved == base` or a path below it.
pub(crate) fn is_inside(path: &str, base: &str) -> bool {
    path.strip_prefix(base.trim_end_matches('/'))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        || path == base
}

/// `split_entry`: the folder and the name of an entry. `folder/link/` and `folder/link/.` name the link too.
pub(crate) fn split_entry(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    let trimmed = if trimmed.is_empty() {
        &path[..path.len().min(1)]
    } else {
        trimmed
    };
    let (parent, name) = split(trimmed);
    if name == "." && !parent.is_empty() {
        return split_entry(parent);
    }
    (parent, name)
}
