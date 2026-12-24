//! `os.path`: paths as texts.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path as FilePath, PathBuf},
};

use rustix::fs::Stat;
use uzers::os::unix::UserExt as _;

use crate::{
    environ,
    errors::InPython,
    os::{self, seconds},
    prelude::*,
    stat,
};

/// `os.path.split(path)` for bytes.
pub(crate) fn split_bytes(path: &[u8]) -> (&[u8], &[u8]) {
    let start = path
        .iter()
        .rposition(|letter| *letter == b'/')
        .map_or(0, |place| place + 1);
    let (head, tail) = path.split_at(start);
    let end = head.iter().rposition(|letter| *letter != b'/');
    // A head of only `/` stays as it is.
    (end.map_or(head, |end| &head[..=end]), tail)
}

pub(crate) fn from_bytes(path: &[u8]) -> PathBuf {
    OsStr::from_bytes(path).into()
}

/// A path as a text. A `Path` becomes a text too.
fn text(args: &Args, place: usize, name: &str) -> Result<String> {
    Ok(args.path(place, name)?.to_string_lossy().into_owned())
}

pub(crate) fn split(path: &str) -> (&str, &str) {
    let (head, tail) = path.split_at(path.rfind('/').map_or(0, |place| place + 1));
    let short = head.trim_end_matches('/');
    (if short.is_empty() { head } else { short }, tail)
}

pub(crate) fn join(first: &str, others: impl IntoIterator<Item = String>) -> String {
    let mut path = first.to_owned();
    for other in others {
        if other.starts_with('/') || path.is_empty() {
            path = other;
        } else {
            if !path.ends_with('/') {
                path.push('/');
            }
            path += &other;
        }
    }
    path
}

fn joined(args: &Args) -> Result<String> {
    let first = text(args, 0, "a")?;
    let others = (1..args.items.len()).map(|place| text(args, place, "p"));
    Ok(join(&first, others.collect::<Result<Vec<_>>>()?))
}

/// The name without its ending, and the ending. Points at the start do not begin an ending.
pub(crate) fn splitext(path: &str) -> (&str, &str) {
    let name = path.rfind('/').map_or(0, |place| place + 1);
    let first = path[name..]
        .find(|letter| letter != '.')
        .map(|place| name + place);
    match (path.rfind('.'), first) {
        (Some(point), Some(first)) if point > first => path.split_at(point),
        _ => (path, ""),
    }
}

pub(crate) fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    let root = if path.starts_with("//") && !path.starts_with("///") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
    {
        let can_go_up = parts.last().is_some_and(|last| *last != "..");
        if part != ".." || !can_go_up && root.is_empty() {
            parts.push(part);
        } else if can_go_up {
            parts.pop();
        }
    }
    let path = root.to_owned() + &parts.join("/");
    if path.is_empty() {
        ".".to_owned()
    } else {
        path
    }
}

pub(crate) fn abspath(path: &str) -> Result<String> {
    if path.starts_with('/') {
        return Ok(normpath(path));
    }
    Ok(normpath(&join(&os::getcwd()?, [path.to_owned()])))
}

/// `os.path.realpath`. Without `is_strict`, a part that does not exist stays as it is.
pub(crate) fn realpath(path: &FilePath, is_strict: bool) -> Result<PathBuf> {
    enum Step {
        Name(Vec<u8>),
        /// The link with this path is done.
        End(PathBuf),
    }
    let names = |path: &[u8]| {
        let names = path.split(|letter| *letter == b'/').rev();
        names
            .map(|name| Step::Name(name.to_vec()))
            .collect::<Vec<_>>()
    };
    let bytes = path.as_os_str().as_bytes();
    let mut rest = names(bytes);
    let mut path = if bytes.starts_with(b"/") {
        PathBuf::from("/")
    } else {
        os::getcwd()?.into()
    };
    let mut seen: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    while let Some(step) = rest.pop() {
        let name = match step {
            Step::End(link) => {
                seen.insert(link, Some(path.clone()));
                continue;
            }
            Step::Name(name) => name,
        };
        match name.as_slice() {
            b"" | b"." => continue,
            b".." => {
                path.pop();
                continue;
            }
            _ => {}
        }
        let next = path.join(from_bytes(&name));
        let kind = match fs::symlink_metadata(&next) {
            Ok(file) => file.file_type(),
            Err(error) if is_strict => return Err(io_error(&error, &[&next])),
            Err(_) => {
                path = next;
                continue;
            }
        };
        if !kind.is_symlink() {
            let has_more = rest.iter().any(|step| matches!(step, Step::Name(_)));
            if is_strict && has_more && !kind.is_dir() {
                return Err(os_error(rustix::io::Errno::NOTDIR.raw_os_error(), &[&next]));
            }
            path = next;
            continue;
        }
        match seen.get(&next) {
            Some(Some(known)) => {
                path.clone_from(known);
                continue;
            }
            Some(None) => {
                if is_strict {
                    fs::metadata(&next).at(&next)?;
                }
                path = next;
                continue;
            }
            None => {}
        }
        let target = match fs::read_link(&next) {
            Ok(target) => target,
            Err(error) if is_strict => return Err(io_error(&error, &[&next])),
            Err(_) => {
                path = next;
                continue;
            }
        };
        if target.is_absolute() {
            path = "/".into();
        }
        seen.insert(next.clone(), None);
        rest.push(Step::End(next));
        rest.extend(names(target.as_os_str().as_bytes()));
    }
    Ok(path)
}

pub(crate) fn expanduser(path: &str) -> String {
    let Some(rest) = path.strip_prefix('~') else {
        return path.to_owned();
    };
    let (name, rest) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let home_of = |user: uzers::User| user.home_dir().to_string_lossy().into_owned();
    let home = if name.is_empty() {
        let own = || uzers::get_user_by_uid(uzers::get_current_uid());
        environ::get("HOME").or_else(|| own().map(home_of))
    } else {
        uzers::get_user_by_name(name).map(home_of)
    };
    let Some(home) = home else {
        return path.to_owned();
    };
    let path = home.trim_end_matches('/').to_owned() + rest;
    if path.is_empty() {
        "/".to_owned()
    } else {
        path
    }
}

/// `$name` and `${name}`. A variable that does not exist stays as it is.
fn expandvars(path: &str) -> String {
    let (mut result, mut rest) = (String::new(), path);
    while let Some(place) = rest.find('$') {
        result += &rest[..place];
        rest = &rest[place..];
        let body = &rest[1..];
        let (name, length) = if let Some(body) = body.strip_prefix('{') {
            match body.find('}') {
                Some(end) => (&body[..end], end + 3),
                None => ("", 1),
            }
        } else {
            let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
            let end = body.find(|letter| !is_name(letter)).unwrap_or(body.len());
            (&body[..end], end + 1)
        };
        match environ::get(name).filter(|_| !name.is_empty()) {
            Some(value) => result += &value,
            None => result += &rest[..length],
        }
        rest = &rest[length..];
    }
    result + rest
}

fn relpath(args: &Args) -> Result<String> {
    let path = text(args, 0, "path")?;
    if path.is_empty() {
        return Err(value_error("no path specified"));
    }
    let start = args.maybe_path(1, "start")?;
    let start = start.map_or(".".to_owned(), |start| start.to_string_lossy().into_owned());
    let (path, start) = (abspath(&path)?, abspath(&start)?);
    let parts = |path: &str| {
        let parts = path.split('/').filter(|part| !part.is_empty());
        parts.map(str::to_owned).collect::<Vec<_>>()
    };
    let (path, start) = (parts(&path), parts(&start));
    let same = path.iter().zip(&start).take_while(|(a, b)| a == b).count();
    let up = (same..start.len()).map(|_| "..".to_owned());
    let all: Vec<_> = up.chain(path[same..].iter().cloned()).collect();
    Ok(if all.is_empty() {
        ".".to_owned()
    } else {
        all.join("/")
    })
}

fn paths(args: &Args, name: &str) -> Result<Vec<String>> {
    let all = match args.need(0, name)? {
        Val::List(list) => list.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        _ => return Err(type_error("a list of paths is needed")),
    };
    let text = |path: &Val| Ok(path_of(path)?.to_string_lossy().into_owned());
    all.iter().map(text).collect()
}

/// The longest start of all texts. It does not look at the parts of a path.
fn commonprefix(args: &Args) -> Result<String> {
    let all = paths(args, "m")?;
    let (Some(least), Some(most)) = (all.iter().min(), all.iter().max()) else {
        return Ok(String::new());
    };
    let same = least.chars().zip(most.chars()).take_while(|(a, b)| a == b);
    Ok(same.map(|(letter, _)| letter).collect())
}

fn commonpath(args: &Args) -> Result<String> {
    let all = paths(args, "paths")?;
    let Some(first) = all.first() else {
        return Err(value_error("commonpath() arg is an empty sequence"));
    };
    let is_absolute = first.starts_with('/');
    if all.iter().any(|path| path.starts_with('/') != is_absolute) {
        return Err(value_error("Can't mix absolute and relative paths"));
    }
    let parts = |path: &String| {
        let parts = path
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".");
        parts.map(str::to_owned).collect::<Vec<_>>()
    };
    let all: Vec<_> = all.iter().map(parts).collect();
    let (least, most) = (all.iter().min(), all.iter().max());
    let same = least.into_iter().flatten().zip(most.into_iter().flatten());
    let same: Vec<_> = same
        .take_while(|(a, b)| a == b)
        .map(|(part, _)| part.as_str())
        .collect();
    Ok(if is_absolute { "/" } else { "" }.to_owned() + &same.join("/"))
}

/// The state of a path or of an open file, for a question that has an answer also when there is no file.
fn state(args: &Args, follows: bool) -> Option<Stat> {
    let value = args.given(0, "path")?;
    if let Some(number) = value.int() {
        let file = crate::descriptors::find(i32::try_from(number).ok()?).ok()?;
        return rustix::fs::fstat(file).ok();
    }
    let path = path_of(value).ok()?;
    if follows {
        rustix::fs::stat(&path)
    } else {
        rustix::fs::lstat(&path)
    }
    .ok()
}

fn is_kind(kind: u32) -> impl Fn(&Args) -> Result<bool> {
    move |args| {
        // A wrong type of argument is still an error.
        if args.given(0, "path").and_then(Val::int).is_none() {
            args.path(0, "path")
                .map(drop)
                .or_else(|error| match error.class() {
                    "builtins:ValueError" => Ok(()),
                    _ => Err(error),
                })?;
        }
        let state = state(args, kind != stat::LINK);
        Ok(state.is_some_and(|state| stat::kind(state.st_mode) == kind))
    }
}

fn exists(args: &Args, follows: bool) -> bool {
    state(args, follows).is_some()
}

fn status(args: &Args) -> Result<Stat> {
    let path = args.path(0, "filename")?;
    rustix::fs::stat(&path).at(&path)
}

fn samefile(args: &Args) -> Result<bool> {
    let (a, b) = (args.path(0, "f1")?, args.path(1, "f2")?);
    let (a, b) = (rustix::fs::stat(&a).at(&a)?, rustix::fs::stat(&b).at(&b)?);
    Ok((a.st_dev, a.st_ino) == (b.st_dev, b.st_ino))
}

fn ismount(args: &Args) -> Result<bool> {
    let path = args.path(0, "path")?;
    let Ok(own) = rustix::fs::lstat(&path) else {
        return Ok(false);
    };
    if stat::kind(own.st_mode) == stat::LINK {
        return Ok(false);
    }
    let above = realpath(&path.join(".."), false)?;
    Ok(rustix::fs::lstat(&above)
        .is_ok_and(|above| above.st_dev != own.st_dev || above.st_ino == own.st_ino))
}

fn pair((a, b): (&str, &str)) -> Val {
    Val::tuple([a.into(), b.into()])
}

/// `posixpath` is the same module, and a rule can also name `os:path.join`.
macro_rules! names {
    ($($name:literal => $work:expr,)*) => {
        &[
            $(
                (concat!("os.path:", $name), quick!($work)),
                (concat!("os:path.", $name), quick!($work)),
                (concat!("posixpath:", $name), quick!($work)),
            )*
        ]
    };
}

pub(crate) static NAMES: Names = names! {
    "join" => joined,
    "split" => |args: &Args| Ok(pair(split(&text(args, 0, "p")?))),
    "basename" => |args: &Args| Ok(split(&text(args, 0, "p")?).1.to_owned()),
    "dirname" => |args: &Args| Ok(split(&text(args, 0, "p")?).0.to_owned()),
    "splitext" => |args: &Args| Ok(pair(splitext(&text(args, 0, "p")?))),
    "splitdrive" => |args: &Args| Ok(pair(("", &text(args, 0, "p")?))),
    "normpath" => |args: &Args| Ok(normpath(&text(args, 0, "path")?)),
    "normcase" => |args: &Args| text(args, 0, "s"),
    "abspath" => |args: &Args| abspath(&text(args, 0, "path")?),
    "realpath" => |args: &Args| {
        let path = realpath(&args.path(0, "filename")?, args.flag(usize::MAX, "strict", false))?;
        Ok(path.to_string_lossy().into_owned())
    },
    "relpath" => relpath,
    "commonprefix" => commonprefix,
    "commonpath" => commonpath,
    "expanduser" => |args: &Args| Ok(expanduser(&text(args, 0, "path")?)),
    "expandvars" => |args: &Args| Ok(expandvars(&text(args, 0, "path")?)),
    "isabs" => |args: &Args| Ok(text(args, 0, "s")?.starts_with('/')),
    "exists" => |args: &Args| Ok(exists(args, true)),
    "lexists" => |args: &Args| Ok(exists(args, false)),
    "isfile" => is_kind(stat::FILE),
    "isdir" => is_kind(stat::FOLDER),
    "islink" => is_kind(stat::LINK),
    "ismount" => ismount,
    "samefile" => samefile,
    "getsize" => |args: &Args| Ok(i128::from(status(args)?.st_size)),
    "getmtime" => |args: &Args| Ok(os::Status(status(args)?).changed()),
    "getatime" => |args: &Args| {
        let status = status(args)?;
        Ok(seconds(status.st_atime, i64::try_from(status.st_atime_nsec).unwrap_or_default()))
    },
    "getctime" => |args: &Args| {
        let status = status(args)?;
        Ok(seconds(status.st_ctime, i64::try_from(status.st_ctime_nsec).unwrap_or_default()))
    },
};
