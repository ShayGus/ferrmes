//! The functions of Python's `os.path` that Hermes compares paths with. A guard that reads a path in another way than
//! Hermes lets a write through: a link to a file that does not exist yet, or a `..` after a link.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use crate::detection::OsFamily;
use crate::re::Re;

static VARIABLE_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\$([a-zA-Z0-9_]+|\{[^}]*\}?)"));

/// The home of this process, for `expanduser`. It is empty when nobody knows it.
pub(crate) fn process_home() -> String {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    match std::env::var_os(name) {
        Some(home) if home.is_empty() => "/".to_owned(),
        Some(home) => home.to_string_lossy().into_owned(),
        None => user_home().unwrap_or_default(),
    }
}

/// The home that the list of users names for this one.
#[cfg(unix)]
pub(crate) fn user_home() -> Option<String> {
    use nix::unistd::{User, getuid};
    home_of(User::from_uid(getuid()))
}

#[cfg(unix)]
fn named_home(name: &str) -> Option<String> {
    home_of(nix::unistd::User::from_name(name))
}

#[cfg(unix)]
fn home_of(user: nix::Result<Option<nix::unistd::User>>) -> Option<String> {
    let user = user.ok().flatten()?;
    Some(user.dir.to_string_lossy().into_owned())
}

#[cfg(not(unix))]
pub(crate) fn user_home() -> Option<String> {
    None
}

#[cfg(not(unix))]
fn named_home(_name: &str) -> Option<String> {
    None
}

/// `os.path.expanduser`, where `home` is the home of the process.
#[must_use]
pub fn expanduser(path: &str, home: &str, os_family: OsFamily) -> String {
    let Some(rest) = path.strip_prefix('~') else {
        return path.to_owned();
    };
    let (name, tail) = rest.split_at(rest.find(separators(os_family)).unwrap_or(rest.len()));
    let home = if name.is_empty() {
        Some(home.to_owned()).filter(|home| !home.is_empty())
    } else {
        named_home(name)
    };
    let Some(home) = home else {
        return path.to_owned();
    };
    let expanded = format!("{}{tail}", home.trim_end_matches(separators(os_family)));
    if expanded.is_empty() {
        "/".to_owned()
    } else {
        expanded
    }
}

/// `os.path.expandvars`: a variable that is not set stays.
pub(crate) fn expandvars(path: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    VARIABLE_RE.replace_all(path, |found| {
        let name = found.get(1).map_or("", |name| name.as_str());
        let name = match name.strip_prefix('{') {
            Some(name) => name.strip_suffix('}'),
            None => Some(name),
        };
        name.and_then(&variable)
            .unwrap_or_else(|| path[found.place(0)].to_owned())
    })
}

/// The signs between the names of a path.
pub(crate) const fn separators(os_family: OsFamily) -> &'static [char] {
    match os_family {
        OsFamily::Windows => &['\\', '/'],
        OsFamily::Linux | OsFamily::Darwin => &['/'],
    }
}

/// `os.path.isabs`
pub(crate) fn isabs(path: &str, os_family: OsFamily) -> bool {
    if os_family != OsFamily::Windows {
        return path.starts_with('/');
    }
    let path = path.replace('/', "\\");
    matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
        || path.starts_with('\\')
}

/// `os.path.join` with one more name
pub(crate) fn join(base: &str, name: &str, os_family: OsFamily) -> String {
    if isabs(name, os_family) || base.is_empty() {
        name.to_owned()
    } else if base.ends_with(separators(os_family)) {
        format!("{base}{name}")
    } else if os_family == OsFamily::Windows {
        format!("{base}\\{name}")
    } else {
        format!("{base}/{name}")
    }
}

/// `os.path.basename`
pub(crate) fn basename(path: &str, os_family: OsFamily) -> &str {
    path.rsplit(separators(os_family)).next().unwrap_or(path)
}

/// `os.path.dirname`
pub(crate) fn dirname(path: &str, os_family: OsFamily) -> &str {
    let separators = separators(os_family);
    let folder = &path[..path.len() - basename(path, os_family).len()];
    match folder.trim_end_matches(separators) {
        "" => folder,
        parent if os_family == OsFamily::Windows && parent.len() == drive_len(parent) => folder,
        parent => parent,
    }
}

/// `str(Path(path))`: the path without `.` and double separators.
#[must_use]
pub fn clean(path: &str, os_family: OsFamily) -> String {
    let windows = os_family == OsFamily::Windows;
    let (drive, rest) = path.split_at(if windows { drive_len(path) } else { 0 });
    let names = rest.trim_start_matches(separators(os_family));
    let separator = if windows { "\\" } else { "/" };
    let root = match rest.len() - names.len() {
        0 => "",
        2 => &separator.repeat(2),
        _ => separator,
    };
    let names: Vec<&str> = names
        .split(separators(os_family))
        .filter(|name| !matches!(*name, "" | "."))
        .collect();
    let clean = format!("{drive}{root}{}", names.join(separator));
    if clean.is_empty() {
        ".".to_owned()
    } else {
        clean
    }
}

/// `os.path.normpath`: the path without `.`, `..` and double separators. It does not look at the disk.
pub(crate) fn normpath(path: &str, os_family: OsFamily) -> String {
    let windows = os_family == OsFamily::Windows;
    let path = if windows {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    };
    let (drive, rest) = path.split_at(if windows { drive_len(&path) } else { 0 });
    let separator = if windows { "\\" } else { "/" };
    let names = rest.trim_start_matches(separator);
    // Two separators at the start have a meaning of their own in POSIX.
    let root = match rest.len() - names.len() {
        0 => "",
        2 if !windows => "//",
        _ => separator,
    };
    let mut kept: Vec<&str> = Vec::new();
    for name in names.split(separator) {
        match name {
            "" | "." => {}
            ".." if kept.last().is_some_and(|last| *last != "..") => {
                kept.pop();
            }
            ".." if !root.is_empty() => {}
            name => kept.push(name),
        }
    }
    let normal = format!("{drive}{root}{}", kept.join(separator));
    if normal.is_empty() {
        ".".to_owned()
    } else {
        normal
    }
}

/// The length of `C:` at the start of a path of Windows.
pub(crate) fn drive_len(path: &str) -> usize {
    match path.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => 2,
        _ => 0,
    }
}

enum Part {
    Name(String),
    /// All names of the target of this link are done.
    EndOfLink(String),
}

/// `os.path.realpath`, where `cwd` is the folder that a relative path starts at. A part of the path that does not exist
/// stays as it is.
#[must_use]
pub fn realpath(path: &str, cwd: &str, os_family: OsFamily) -> String {
    if cfg!(windows) || os_family == OsFamily::Windows {
        return windows_realpath(path, cwd);
    }
    if !path.starts_with('/') && cwd.is_empty() {
        return normpath(path, os_family);
    }
    let parts = |path: &str| {
        path.rsplit('/')
            .map(|name| Part::Name(name.to_owned()))
            .collect::<Vec<_>>()
    };
    let mut rest = parts(path);
    let mut real = if path.starts_with('/') {
        "/".to_owned()
    } else {
        cwd.to_owned()
    };
    let mut links: HashMap<String, Option<String>> = HashMap::new();
    while let Some(part) = rest.pop() {
        let name = match part {
            Part::EndOfLink(link) => {
                links.insert(link, Some(real.clone()));
                continue;
            }
            Part::Name(name) => name,
        };
        match name.as_str() {
            "" | "." => continue,
            ".." => {
                real.truncate(real.rfind('/').unwrap_or(0).max(1));
                continue;
            }
            _ => {}
        }
        let next = join(&real, &name, os_family);
        let is_link = fs::symlink_metadata(&next).is_ok_and(|about| about.is_symlink());
        if !is_link {
            real = next;
            continue;
        }
        if let Some(known) = links.get(&next) {
            // A link that is not done yet leads to itself.
            real = known.clone().unwrap_or(next);
            continue;
        }
        let Ok(target) = fs::read_link(&next) else {
            real = next;
            continue;
        };
        let target = target.to_string_lossy();
        if target.starts_with('/') {
            "/".clone_into(&mut real);
        }
        links.insert(next.clone(), None);
        rest.push(Part::EndOfLink(next));
        rest.extend(parts(&target));
    }
    real
}

/// The parts of the path that exist, from the system, and the rest as it is.
fn windows_realpath(path: &str, cwd: &str) -> String {
    let full = normpath(&join(cwd, path, OsFamily::Windows), OsFamily::Windows);
    let mut start = Path::new(&full);
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = fs::canonicalize(start) {
            let real = real.to_string_lossy();
            let real = real.strip_prefix(r"\\?\").unwrap_or(&real).to_owned();
            return rest.iter().rev().fold(real, |real, name: &String| {
                join(&real, name, OsFamily::Windows)
            });
        }
        let (Some(parent), Some(name)) = (start.parent(), start.file_name()) else {
            return full;
        };
        rest.push(name.to_string_lossy().into_owned());
        start = parent;
    }
}

/// `os.access(path, os.X_OK)`: whether this user can enter the folder.
pub(crate) fn can_enter(path: &str) -> bool {
    let is_folder = Path::new(path).is_dir();
    #[cfg(unix)]
    let may_enter = nix::unistd::access(path, nix::unistd::AccessFlags::X_OK).is_ok();
    #[cfg(not(unix))]
    let may_enter = true;
    is_folder && may_enter
}
