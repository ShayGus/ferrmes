//! Paths as `pathlib` and `os.path` of Python handle them.

use std::{
    env, fs, io,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

use nix::unistd::{Uid, User};
use regex::{Captures, Regex};

use super::env::var;
use crate::{
    python::pattern,
    rules::{live::Live, values::HermesPath},
    step::Step,
};

/// `Path(text)`: without `.` and without a slash at the end.
pub(crate) fn path(text: &str) -> PathBuf {
    tidy(Path::new(text))
}

/// The same for a path that Rust made.
pub(crate) fn tidy(path: &Path) -> PathBuf {
    let parts = path.components().filter(|part| *part != Component::CurDir);
    let tidy: PathBuf = parts.collect();
    if tidy.as_os_str().is_empty() {
        ".".into()
    } else {
        tidy
    }
}

/// The path as an object of Python.
pub(crate) fn sent(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

/// The text of a path.
pub(crate) fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `Path.home()`.
pub(crate) async fn user_home(near: &Live<'_>) -> Step<PathBuf> {
    Ok(match var(near, "HOME").await? {
        Some(home) => path(&home),
        None => account_home().unwrap_or_else(|| "~".into()),
    })
}

/// The home that the system has for this user.
pub(crate) fn account_home() -> Option<PathBuf> {
    Some(User::from_uid(Uid::current()).ok()??.dir)
}

/// The home of another user of the system.
pub(crate) fn home_of_user(name: &str) -> Option<PathBuf> {
    Some(User::from_name(name).ok()??.dir)
}

/// `Path(os.path.expanduser(os.path.expandvars(text)))`.
pub(crate) async fn expand(near: &Live<'_>, given: &str) -> Step<PathBuf> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$(?:(\w+)|\{([^}]*)\})"));
    if !given.contains('$') {
        return expand_user(near, given).await;
    }
    // A variable that is not set stays as it is. The crate `shellexpand` also takes `${NAME:-other}`, and Python does not.
    let mut known = Vec::new();
    for found in NAME.captures_iter(given) {
        let name = name_in(&found);
        known.push((name.to_owned(), var(near, name).await?));
    }
    let full = NAME.replace_all(given, |found: &Captures<'_>| {
        let name = name_in(found);
        let value = known.iter().find(|(known, _)| known == name);
        value
            .and_then(|(_, value)| value.clone())
            .unwrap_or_else(|| found[0].to_owned())
    });
    expand_user(near, &full).await
}

fn name_in<'a>(found: &Captures<'a>) -> &'a str {
    let name = found.get(1).or_else(|| found.get(2));
    name.map_or("", |name| name.as_str())
}

/// `Path(text).expanduser()`.
pub(crate) async fn expand_user(near: &Live<'_>, given: &str) -> Step<PathBuf> {
    let Some(rest) = given.strip_prefix('~') else {
        return Ok(path(given));
    };
    let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));
    let home = if name.is_empty() {
        user_home(near).await?
    } else {
        match home_of_user(name) {
            Some(home) => home,
            None => return Ok(path(given)),
        }
    };
    Ok(tidy(&home.join(rest.trim_start_matches('/'))))
}

/// Whether the path has a part `..`.
pub(crate) fn has_parent_part(path: &Path) -> bool {
    path.components().any(|part| part == Component::ParentDir)
}

/// The path without `..`, as the system reads it: a link counts as the folder that it names. The other links stay.
pub(crate) fn without_parent_parts(spelled: &Path) -> PathBuf {
    let full = if spelled.is_absolute() {
        spelled.to_owned()
    } else {
        env::current_dir().unwrap_or_default().join(spelled)
    };
    let mut path = PathBuf::from("/");
    for part in full.components() {
        match part {
            Component::ParentDir => {
                if path.is_symlink() {
                    path = real(&path);
                }
                path.pop();
            }
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    path
}

/// `Path(path).resolve()`. The last parts do not have to exist.
pub(crate) fn real(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    let full = if path.is_absolute() {
        path.to_owned()
    } else {
        env::current_dir().unwrap_or_default().join(path)
    };
    crate::files::resolve(&full)
}

/// Whether two paths name one folder. It is true when nobody can say it.
pub(crate) fn may_be_one(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let place = |path: &Path| -> io::Result<_> {
        let facts = fs::metadata(path)?;
        Ok((facts.dev(), facts.ino()))
    };
    match (place(left), place(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => true,
    }
}
