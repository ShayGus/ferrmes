//! `pathlib`. The paths are in the store ([`Path`]), and their methods are here.

use std::{
    cmp::Ordering,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path as FilePath, PathBuf},
};

use futures_util::future::BoxFuture;
use rustix::{
    fs::{AtFlags, Mode, OFlags, Timespec, Timestamps},
    io::Errno,
};

use crate::{
    any::Generic,
    arguments::class_name,
    codec::Codec,
    errors::InPython,
    fnmatch::Glob,
    io::{Options, open_path},
    iterate::{Source, iterator, over},
    os::{self, Status},
    os_path,
    prelude::*,
    stat,
};

/// The path of `self`.
fn own(args: &Args) -> Result<PathBuf> {
    Path::get(args.items.first().unwrap_or(&Val::None))
        .ok_or_else(|| type_error("this method is only for paths"))
}

/// A path of the same class as `self`.
fn like(args: &Args, path: impl AsRef<FilePath>) -> Val {
    match args.items.first().and_then(Val::as_object::<Path>) {
        Some(own) => own.like(path),
        None => Path::of(path),
    }
}

/// `Path(*segments)`.
fn joined(args: &Args, from: usize) -> Result<PathBuf> {
    let mut path = PathBuf::new();
    for part in &args.items[from.min(args.items.len())..] {
        if matches!(part, Val::Bytes(_)) || Path::get(part).is_none() && text_of(part).is_none() {
            let class = class_name(part);
            return Err(type_error(format!(
                "argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{class}'"
            )));
        }
        // `Path("a", "")` is `a`, and `push` of an empty path only adds a `/`.
        path.push(path_of(part)?);
    }
    Ok(path)
}

fn shown(path: &FilePath) -> String {
    path.to_string_lossy().into_owned()
}

fn home(_: &Args) -> Result<Val> {
    let home = os_path::expanduser("~");
    if home == "~" {
        return Err(Error::new(
            "builtins:RuntimeError",
            "Could not determine home directory.",
        ));
    }
    Ok(Path::of(home))
}

fn join_path(args: &Args) -> Result<Val> {
    Ok(like(args, own(args)?.join(joined(args, 1)?)))
}

fn divide(args: &Args) -> Result<Val> {
    let other = args.given(1, "key").unwrap_or(&Val::None);
    if matches!(other, Val::Bytes(_)) || Path::get(other).is_none() && text_of(other).is_none() {
        let (a, b) = (class_name(&args.items[0]), class_name(other));
        return Err(type_error(format!(
            "unsupported operand type(s) for /: '{a}' and '{b}'"
        )));
    }
    join_path(args)
}

fn divide_by(args: &Args) -> Result<Val> {
    Ok(like(args, args.path(1, "key")?.join(own(args)?)))
}

fn with_name(args: &Args, name: &str) -> Result<Val> {
    let path = own(args)?;
    if name.is_empty() || name.contains('/') || name == "." {
        return Err(value_error(format!(
            "Invalid name {}",
            Val::from(name).repr()
        )));
    }
    if own_name(args).is_empty() {
        let shown = args.items[0].repr();
        return Err(value_error(format!("{shown} has an empty name")));
    }
    let text = shown(&path);
    let (head, _) = text.split_at(text.rfind('/').map_or(0, |place| place + 1));
    Ok(like(args, head.to_owned() + name))
}

/// `path.name`.
fn own_name(args: &Args) -> String {
    let own = args.items.first().and_then(Val::as_object::<Path>);
    own.map_or_default(|own| String::from_utf8_lossy(own.name()).into_owned())
}

fn stem_and_suffix(args: &Args) -> (String, String) {
    let own = args.items.first().and_then(Val::as_object::<Path>);
    own.map_or_default(|own| {
        let (stem, suffix) = own.stem_and_suffix();
        let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
        (text(stem), text(suffix))
    })
}

fn with_stem(args: &Args) -> Result<Val> {
    let (stem, suffix) = (args.text(1, "stem")?, stem_and_suffix(args).1);
    if suffix.is_empty() {
        return with_name(args, stem);
    }
    if stem.is_empty() {
        let shown = args.items[0].repr();
        return Err(value_error(format!("{shown} has a non-empty suffix")));
    }
    with_name(args, &(stem.to_owned() + &suffix))
}

fn with_suffix(args: &Args) -> Result<Val> {
    let suffix = args.text(1, "suffix")?;
    let stem = stem_and_suffix(args).0;
    if stem.is_empty() {
        let shown = args.items[0].repr();
        return Err(value_error(format!("{shown} has an empty name")));
    }
    if !suffix.is_empty() && !suffix.starts_with('.') {
        return Err(value_error(format!(
            "Invalid suffix {}",
            Val::from(suffix).repr()
        )));
    }
    with_name(args, &(stem + suffix))
}

/// The parts of a path: its root, and each name.
fn parts(path: &FilePath) -> Vec<Vec<u8>> {
    let bytes = path.as_os_str().as_bytes();
    let root = bytes.iter().take_while(|letter| **letter == b'/').count();
    let names = bytes[root..].split(|letter| *letter == b'/');
    let names = names
        .filter(|name| !name.is_empty() && *name != b".")
        .map(<[u8]>::to_vec);
    (root > 0)
        .then(|| bytes[..root].to_vec())
        .into_iter()
        .chain(names)
        .collect()
}

fn normal(path: &FilePath) -> PathBuf {
    Path::get(&Path::of(path)).unwrap_or_default()
}

fn relative_to(args: &Args) -> Result<Val> {
    let (path, other) = (own(args)?, normal(&args.path(1, "other")?));
    let (own_parts, mut above) = (parts(&path), parts(&other));
    let mut up = 0;
    while !own_parts.starts_with(&above) {
        let refuse = |text: String| Err(value_error(text));
        let (a, b) = (
            Val::from(shown(&path)).repr(),
            Val::from(shown(&other)).repr(),
        );
        if !args.flag(2, "walk_up", false) {
            return refuse(format!("{a} is not in the subpath of {b}"));
        }
        match above.pop() {
            Some(name) if name == b".." => {
                return refuse(format!("'..' segment in {b} cannot be walked"));
            }
            Some(name) if !name.starts_with(b"/") => up += 1,
            _ => return refuse(format!("{a} and {b} have different anchors")),
        }
    }
    let names = own_parts[above.len()..]
        .iter()
        .map(|name| os_path::from_bytes(name));
    let all: PathBuf = (0..up).map(|_| PathBuf::from("..")).chain(names).collect();
    Ok(like(args, all))
}

fn is_relative_to(args: &Args) -> Result<bool> {
    let other = normal(&args.path(1, "other")?);
    Ok(parts(&own(args)?).starts_with(&parts(&other)))
}

/// `path.match(pattern)`: a relative pattern has to fit at the end.
fn matches(args: &Args, is_full: bool) -> Result<bool> {
    let (path, pattern) = (own(args)?, args.path(1, "path_pattern")?);
    let (names, pattern) = (parts(&path), parts(&pattern));
    if pattern.is_empty() {
        return if is_full {
            Ok(names.is_empty())
        } else {
            Err(value_error("empty pattern"))
        };
    }
    let text = |name: &Vec<u8>| String::from_utf8_lossy(name).into_owned();
    let (names, pattern): (Vec<_>, Vec<_>) = (
        names.iter().map(text).collect(),
        pattern.iter().map(text).collect(),
    );
    if is_full {
        return Ok(fits(&names, &pattern));
    }
    let is_absolute = pattern[0].starts_with('/');
    if names.len() < pattern.len() || is_absolute && names.len() != pattern.len() {
        return Ok(false);
    }
    let last = &names[names.len() - pattern.len()..];
    Ok(last
        .iter()
        .zip(&pattern)
        .all(|(name, pattern)| Glob::new(pattern).fits(name)))
}

/// Whether the names fit the pattern, where `**` is any number of names.
fn fits(names: &[String], pattern: &[String]) -> bool {
    match pattern.split_first() {
        None => names.is_empty(),
        Some((first, rest)) if first == "**" => {
            (0..=names.len()).any(|count| fits(&names[count..], rest))
        }
        Some((first, rest)) => {
            let next = names.split_first();
            next.is_some_and(|(name, names)| Glob::new(first).fits(name) && fits(names, rest))
        }
    }
}

/// The order of Python: name after name.
fn compare(args: &Args) -> Result<Ordering> {
    let other = args.given(1, "other").unwrap_or(&Val::None);
    let other = Path::get(other).ok_or_else(|| {
        let (a, b) = (class_name(&args.items[0]), class_name(other));
        type_error(format!(
            "'<' not supported between instances of '{a}' and '{b}'"
        ))
    })?;
    let key = |path: &FilePath| {
        let text = shown(path);
        text.split('/').map(str::to_owned).collect::<Vec<_>>()
    };
    Ok(key(&own(args)?).cmp(&key(&other)))
}

fn status(args: &Args) -> Result<Val> {
    let path = own(args)?;
    let stat = if args.flag(usize::MAX, "follow_symlinks", true) {
        rustix::fs::stat(&path)
    } else {
        rustix::fs::lstat(&path)
    };
    Ok(Val::object(Status(stat.at(&path)?)))
}

/// The kind of file, or `None` when there is none that the gateway can see.
fn kind(args: &Args) -> Result<Option<u32>> {
    let path = own(args)?;
    let stat = if args.flag(usize::MAX, "follow_symlinks", true) {
        rustix::fs::stat(&path)
    } else {
        rustix::fs::lstat(&path)
    };
    Ok(stat.ok().map(|stat| stat::kind(stat.st_mode)))
}

fn is_link(args: &Args) -> Result<bool> {
    let stat = rustix::fs::lstat(own(args)?);
    Ok(stat.is_ok_and(|stat| stat::kind(stat.st_mode) == stat::LINK))
}

fn read_bytes(args: &Args) -> Result<Vec<u8>> {
    let path = own(args)?;
    fs::read(&path).at(&path)
}

/// `path.read_text(encoding, errors, newline)`. Each kind of line break becomes `\n`.
fn read_text(args: &Args) -> Result<String> {
    let text = |place, name| args.maybe_text(place, name);
    let codec = Codec::named(text(1, "encoding").as_deref().unwrap_or("utf-8"))?;
    let bytes = read_bytes(args)?;
    let decoded = codec.decode(&bytes, text(2, "errors").as_deref().unwrap_or("strict"))?;
    Ok(if text(3, "newline").is_none() && decoded.contains('\r') {
        decoded.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        decoded
    })
}

fn write_all(path: &FilePath, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes).at(path)
}

fn write_bytes(args: &Args) -> Result<usize> {
    let data = args.need(1, "data")?;
    let bytes = data.bytes().ok_or_else(|| {
        let class = class_name(data);
        type_error(format!(
            "memoryview: a bytes-like object is required, not '{class}'"
        ))
    })?;
    write_all(&own(args)?, bytes)?;
    Ok(bytes.len())
}

fn write_text(args: &Args) -> Result<usize> {
    let data = args.given(1, "data").unwrap_or(&Val::None);
    let text = data.text().ok_or_else(|| {
        let class = class_name(data);
        type_error(format!("data must be str, not {class}"))
    })?;
    let option = |place, name| args.maybe_text(place, name);
    let codec = Codec::named(option(2, "encoding").as_deref().unwrap_or("utf-8"))?;
    let lines = match option(4, "newline").as_deref() {
        Some(newline @ ("\r" | "\r\n")) => &text.replace('\n', newline),
        _ => text,
    };
    // The file is empty before the text is encoded, as in Python.
    let path = own(args)?;
    let bytes = codec.encode(lines, option(3, "errors").as_deref().unwrap_or("strict"));
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            write_all(&path, b"")?;
            return Err(error);
        }
    };
    write_all(&path, &bytes)?;
    Ok(text.chars().count())
}

fn open(args: &Args) -> Result<Val> {
    let path = own(args)?;
    let name = args.items[0].to_text();
    open_path(&path, name.into(), &Options::of(args, 1)?)
}

fn mode(args: &Args, place: usize, default: u32) -> Result<Mode> {
    let mode = args
        .whole(place, "mode")?
        .and_then(|mode| u32::try_from(mode).ok());
    Ok(Mode::from_raw_mode(mode.unwrap_or(default)))
}

fn mkdir(args: &Args) -> Result<()> {
    let (parents, may_exist) = (
        args.flag(2, "parents", false),
        args.flag(3, "exist_ok", false),
    );
    make_folder(&own(args)?, mode(args, 1, 0o777)?, parents, may_exist)
}

fn make_folder(path: &FilePath, mode: Mode, parents: bool, may_exist: bool) -> Result<()> {
    match rustix::fs::mkdir(path, mode) {
        Err(Errno::NOENT) if parents && path.parent().is_some_and(|above| above != path) => {
            let above = path.parent().filter(|above| !above.as_os_str().is_empty());
            let above = above.unwrap_or(FilePath::new("."));
            make_folder(above, Mode::from_raw_mode(0o777), true, true)?;
            make_folder(path, mode, false, may_exist)
        }
        Err(error) if error != Errno::NOENT && may_exist && path.is_dir() => Ok(()),
        done => done.at(path),
    }
}

fn unlink(args: &Args) -> Result<()> {
    let path = own(args)?;
    match rustix::fs::unlink(&path) {
        Err(Errno::NOENT) if args.flag(1, "missing_ok", false) => Ok(()),
        done => done.at(&path),
    }
}

fn touch(args: &Args) -> Result<()> {
    let (path, may_exist) = (own(args)?, args.flag(2, "exist_ok", true));
    if may_exist {
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: rustix::fs::UTIME_NOW,
        };
        let times = Timestamps {
            last_access: now,
            last_modification: now,
        };
        if rustix::fs::utimensat(rustix::fs::CWD, &path, &times, AtFlags::empty()).is_ok() {
            return Ok(());
        }
    }
    let mut flags = OFlags::CREATE | OFlags::WRONLY | OFlags::CLOEXEC;
    flags.set(OFlags::EXCL, !may_exist);
    rustix::fs::open(&path, flags, mode(args, 1, 0o666)?)
        .at(&path)
        .map(drop)
}

/// `path.rename(target)` and `path.replace(target)`.
fn rename(args: &Args) -> Result<Val> {
    let (path, target) = (own(args)?, args.path(1, "target")?);
    fs::rename(&path, &target).map_err(|error| io_error(&error, &[&path, &target]))?;
    Ok(like(args, target))
}

fn iterdir(args: &Args) -> Result<Val> {
    let path = own(args)?;
    let mut all = Vec::new();
    for entry in fs::read_dir(&path).at(&path)? {
        all.push(like(args, path.join(entry.at(&path)?.file_name())));
    }
    Ok(over(all))
}

/// The files that fit a pattern. A step looks at one folder.
struct Found {
    own: Arc<Path>,
    /// Paths with the part of the pattern that they still need.
    next: Vec<(PathBuf, usize)>,
    pattern: Vec<String>,
    follows: bool,
    only_folders: bool,
    seen: std::collections::HashSet<PathBuf>,
    has_twice: bool,
}

impl Found {
    fn advance(&mut self) -> Option<PathBuf> {
        while let Some((path, place)) = self.next.pop() {
            let Some(part) = self.pattern.get(place) else {
                let fits = !self.only_folders || path.is_dir();
                if fits && (!self.has_twice || self.seen.insert(path.clone())) {
                    return Some(path);
                }
                continue;
            };
            if part == ".." || !part.contains(['*', '?', '[']) {
                let next = path.join(part);
                if next.symlink_metadata().is_ok() {
                    self.next.push((next, place + 1));
                }
                continue;
            }
            let folder = if path.as_os_str().is_empty() {
                FilePath::new(".")
            } else {
                &path
            };
            let entries = fs::read_dir(folder);
            let mut entries: Vec<_> = entries.into_iter().flatten().flatten().collect();
            entries.reverse();
            if part == "**" {
                for entry in entries {
                    let is_folder = entry.file_type().is_ok_and(|kind| {
                        kind.is_dir() || self.follows && kind.is_symlink() && entry.path().is_dir()
                    });
                    let next = path.join(entry.file_name());
                    let is_last = place + 1 == self.pattern.len();
                    if is_folder {
                        self.next.push((next, place));
                    } else if is_last && !self.only_folders {
                        self.next.push((next, place + 1));
                    }
                }
                self.next.push((path, place + 1));
                continue;
            }
            let (glob, is_last) = (Glob::new(part), place + 1 == self.pattern.len());
            for entry in entries {
                let name = entry.file_name();
                if glob.fits(&name.to_string_lossy()) && (is_last || entry.path().is_dir()) {
                    self.next.push((path.join(name), place + 1));
                }
            }
        }
        None
    }
}

impl Source for Found {
    fn next<'a>(&'a mut self, _: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        let next = self.advance();
        let next = next.map(|path| self.own.like(path));
        Box::pin(async { Ok(next) })
    }
}

fn glob(args: &Args, first: Option<&str>) -> Result<Val> {
    let given = args.path(1, "pattern")?;
    let text = shown(&given);
    if text.starts_with('/') {
        return Err(Error::new(
            "builtins:NotImplementedError",
            "Non-relative patterns are unsupported",
        ));
    }
    let names = text
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let mut pattern: Vec<_> = first.into_iter().chain(names).map(str::to_owned).collect();
    if pattern.is_empty() {
        return Err(value_error(format!(
            "Unacceptable pattern: {}",
            Val::from(text).repr()
        )));
    }
    pattern.dedup_by(|a, b| a == "**" && b == "**");
    let path = own(args)?;
    let path = if path.as_os_str() == "." {
        PathBuf::new()
    } else {
        path
    };
    let found = Found {
        own: args.me()?,
        next: vec![(path, 0)],
        has_twice: pattern.iter().filter(|part| *part == "**").count() > 1,
        pattern,
        follows: args.flag(usize::MAX, "recurse_symlinks", false),
        only_folders: text.ends_with('/'),
        seen: std::collections::HashSet::new(),
    };
    Ok(iterator("builtins:generator", found))
}

fn expanduser(args: &Args) -> Result<Val> {
    let path = shown(&own(args)?);
    if !path.starts_with('~') {
        return Ok(args.items[0].clone());
    }
    let whole = os_path::expanduser(&path);
    if whole.starts_with('~') {
        return Err(Error::new(
            "builtins:RuntimeError",
            "Could not determine home directory.",
        ));
    }
    Ok(like(args, whole))
}

fn absolute(args: &Args) -> Result<Val> {
    let path = own(args)?;
    if path.is_absolute() {
        return Ok(args.items[0].clone());
    }
    Ok(like(args, FilePath::new(&os::getcwd()?).join(path)))
}

/// `path.owner()`.
fn owner(args: &Args) -> Result<String> {
    let path = own(args)?;
    let number = rustix::fs::stat(&path).at(&path)?.st_uid;
    let user = uzers::get_user_by_uid(number);
    user.map(|user| user.name().to_string_lossy().into_owned())
        .ok_or_else(|| {
            Error::new(
                "builtins:KeyError",
                format!("getpwuid(): uid not found: {number}"),
            )
        })
}

/// `path.group()`.
fn group(args: &Args) -> Result<String> {
    let path = own(args)?;
    let number = rustix::fs::stat(&path).at(&path)?.st_gid;
    let group = uzers::get_group_by_gid(number);
    group
        .map(|group| group.name().to_string_lossy().into_owned())
        .ok_or_else(|| {
            Error::new(
                "builtins:KeyError",
                format!("getgrgid(): gid not found: {number}"),
            )
        })
}

fn as_uri(args: &Args) -> Result<String> {
    let path = own(args)?;
    if !path.is_absolute() {
        return Err(value_error(
            "relative paths can't be expressed as file URIs",
        ));
    }
    Ok("file://".to_owned() + &crate::urllib_parse::quote(path.as_os_str().as_bytes(), "/"))
}

/// `path.walk()` gives paths where `os.walk` gives texts.
async fn walk(args: Args, world: &World) -> Result {
    let own: Arc<Path> = args.me()?;
    let mut given = args.clone();
    given.items[0] = shown(own.path()).into();
    let walk = world.name("os:walk")?;
    let steps = world.run(&walk, given).await?;
    Ok(iterator("builtins:generator", Steps { own, steps }))
}

struct Steps {
    own: Arc<Path>,
    steps: Val,
}

impl Source for Steps {
    fn next<'a>(&'a mut self, world: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async {
            let step = match world.call(&self.steps, "__next__", Args::default()).await {
                Err(error) if error.class() == "builtins:StopIteration" => return Ok(None),
                step => step?,
            };
            let mut parts = Generic::items(world, &step).await?;
            if let Some(first) = parts.first_mut() {
                *first = self.own.like(first.to_text());
            }
            Ok(Some(Val::tuple(parts)))
        })
    }
}

/// `path.copy(target)`: a copy of a file, or of a folder with all that is in it.
async fn copy(args: Args, world: &World) -> Result {
    let (path, target) = (own(&args)?, args.path(1, "target")?);
    let answer = like(&args, &target);
    let copy = world.name(if path.is_dir() {
        "shutil:copytree"
    } else {
        "shutil:copyfile"
    })?;
    let given = [path, target].map(|path| Val::from(shown(&path)));
    world.run(&copy, Args::new(given)).await?;
    Ok(answer)
}

fn move_to(args: &Args) -> Result<Val> {
    let target = args.path(1, "target")?;
    crate::shutil::move_file(&own(args)?, &target)?;
    Ok(like(args, target))
}

const PURE: &[&str] = &["pathlib:PurePath", "os:PathLike"];

pub(crate) static NAMES: Names = &[
    (
        "pathlib:PurePath",
        class!(
            &["os:PathLike"],
            quickly!(|args: &Args| Ok(Path::pure(joined(args, 0)?)))
        ),
    ),
    (
        "pathlib:PurePosixPath",
        class!(
            PURE,
            quickly!(|args: &Args| Ok(Path::pure(joined(args, 0)?)))
        ),
    ),
    (
        "pathlib:Path",
        class!(PURE, quickly!(|args: &Args| Ok(Path::of(joined(args, 0)?)))),
    ),
    (
        "pathlib:PosixPath",
        class!(
            &["pathlib:Path", "pathlib:PurePosixPath"],
            quickly!(|args: &Args| Ok(Path::of(joined(args, 0)?)))
        ),
    ),
    ("pathlib:Path.home", quick!(home)),
    (
        "pathlib:Path.cwd",
        quick!(|_: &Args| Ok(Path::of(os::getcwd()?))),
    ),
    ("pathlib:PurePath.joinpath", quick!(join_path)),
    (
        "pathlib:PurePath.with_segments",
        quick!(|args: &Args| Ok(like(args, joined(args, 1)?))),
    ),
    ("pathlib:PurePath.__truediv__", quick!(divide)),
    ("pathlib:PurePath.__rtruediv__", quick!(divide_by)),
    (
        "pathlib:PurePath.with_name",
        quick!(|args: &Args| with_name(args, args.text(1, "name")?)),
    ),
    ("pathlib:PurePath.with_stem", quick!(with_stem)),
    ("pathlib:PurePath.with_suffix", quick!(with_suffix)),
    ("pathlib:PurePath.relative_to", quick!(relative_to)),
    ("pathlib:PurePath.is_relative_to", quick!(is_relative_to)),
    (
        "pathlib:PurePath.is_absolute",
        quick!(|args: &Args| Ok(own(args)?.is_absolute())),
    ),
    (
        "pathlib:PurePath.as_posix",
        quick!(|args: &Args| Ok(shown(&own(args)?))),
    ),
    ("pathlib:PurePath.as_uri", quick!(as_uri)),
    (
        "pathlib:PurePath.match",
        quick!(|args: &Args| matches(args, false)),
    ),
    (
        "pathlib:PurePath.full_match",
        quick!(|args: &Args| matches(args, true)),
    ),
    (
        "pathlib:PurePath.__fspath__",
        quick!(|args: &Args| Ok(shown(&own(args)?))),
    ),
    (
        "pathlib:PurePath.__str__",
        quick!(|args: &Args| Ok(shown(&own(args)?))),
    ),
    (
        "pathlib:PurePath.__bytes__",
        quick!(|args: &Args| Ok(own(args)?.as_os_str().as_bytes().to_vec())),
    ),
    (
        "pathlib:PurePath.__lt__",
        quick!(|args: &Args| Ok(compare(args)?.is_lt())),
    ),
    (
        "pathlib:PurePath.__le__",
        quick!(|args: &Args| Ok(compare(args)?.is_le())),
    ),
    (
        "pathlib:PurePath.__gt__",
        quick!(|args: &Args| Ok(compare(args)?.is_gt())),
    ),
    (
        "pathlib:PurePath.__ge__",
        quick!(|args: &Args| Ok(compare(args)?.is_ge())),
    ),
    ("pathlib:Path.stat", quick!(status)),
    ("pathlib:Path.lstat", quick!(|args: &Args| os::lstat(args))),
    (
        "pathlib:Path.exists",
        quick!(|args: &Args| Ok(kind(args)?.is_some())),
    ),
    (
        "pathlib:Path.is_file",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::FILE))),
    ),
    (
        "pathlib:Path.is_dir",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::FOLDER))),
    ),
    (
        "pathlib:Path.is_socket",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::SOCKET))),
    ),
    (
        "pathlib:Path.is_fifo",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::PIPE))),
    ),
    (
        "pathlib:Path.is_block_device",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::BLOCKS))),
    ),
    (
        "pathlib:Path.is_char_device",
        quick!(|args: &Args| Ok(kind(args)? == Some(stat::LETTERS))),
    ),
    ("pathlib:Path.is_symlink", quick!(is_link)),
    ("pathlib:Path.is_junction", quick!(|_: &Args| Ok(false))),
    (
        "pathlib:Path.is_mount",
        calls!(async |args: Args, world: &World| {
            world.run(&world.name("os.path:ismount")?, args).await
        }),
    ),
    (
        "pathlib:Path.samefile",
        quick!(|args: &Args| {
            let (a, b) = (own(args)?, args.path(1, "other_path")?);
            let (a, b) = (rustix::fs::stat(&a).at(&a)?, rustix::fs::stat(&b).at(&b)?);
            Ok((a.st_dev, a.st_ino) == (b.st_dev, b.st_ino))
        }),
    ),
    ("pathlib:Path.open", slow!(open)),
    ("pathlib:Path.read_text", slow!(read_text)),
    ("pathlib:Path.read_bytes", slow!(read_bytes)),
    ("pathlib:Path.write_text", slow!(write_text)),
    ("pathlib:Path.write_bytes", slow!(write_bytes)),
    ("pathlib:Path.iterdir", slow!(iterdir)),
    ("pathlib:Path.glob", quick!(|args: &Args| glob(args, None))),
    (
        "pathlib:Path.rglob",
        quick!(|args: &Args| glob(args, Some("**"))),
    ),
    ("pathlib:Path.walk", calls!(walk)),
    ("pathlib:Path.mkdir", quick!(mkdir)),
    (
        "pathlib:Path.rmdir",
        quick!(|args: &Args| {
            let path = own(args)?;
            rustix::fs::rmdir(&path).at(&path)
        }),
    ),
    ("pathlib:Path.unlink", quick!(unlink)),
    ("pathlib:Path.touch", quick!(touch)),
    ("pathlib:Path.rename", quick!(rename)),
    ("pathlib:Path.replace", quick!(rename)),
    ("pathlib:Path.copy", calls!(copy)),
    ("pathlib:Path.move", slow!(move_to)),
    (
        "pathlib:Path.chmod",
        quick!(|args: &Args| {
            let path = own(args)?;
            rustix::fs::chmod(&path, mode(args, 1, 0)?).at(&path)
        }),
    ),
    (
        "pathlib:Path.symlink_to",
        quick!(|args: &Args| {
            let (path, target) = (own(args)?, args.path(1, "target")?);
            rustix::fs::symlink(&target, &path)
                .map_err(|error| io_error(&error.into(), &[&target, &path]))
        }),
    ),
    (
        "pathlib:Path.hardlink_to",
        quick!(|args: &Args| {
            let (path, target) = (own(args)?, args.path(1, "target")?);
            rustix::fs::link(&target, &path)
                .map_err(|error| io_error(&error.into(), &[&target, &path]))
        }),
    ),
    (
        "pathlib:Path.readlink",
        quick!(|args: &Args| {
            let path = own(args)?;
            Ok(like(args, fs::read_link(&path).at(&path)?))
        }),
    ),
    ("pathlib:Path.owner", quick!(owner)),
    ("pathlib:Path.group", quick!(group)),
    ("pathlib:Path.expanduser", quick!(expanduser)),
    ("pathlib:Path.absolute", quick!(absolute)),
    (
        "pathlib:Path.resolve",
        quick!(|args: &Args| {
            Ok(like(
                args,
                os_path::realpath(&own(args)?, args.flag(1, "strict", false))?,
            ))
        }),
    ),
];
