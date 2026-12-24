//! `shutil`: copies of files and folders.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path as FilePath, PathBuf},
};

use futures_util::future::BoxFuture;
use rustix::{
    fs::{AtFlags, Mode, Timespec, Timestamps},
    io::Errno,
};

use crate::{
    environ, errors::InPython, fnmatch::Glob, forms::apart, os_path, prelude::*, record::Record,
};

const DEFAULT_PATH: &str = "/bin:/usr/bin";

fn text(path: &FilePath) -> Val {
    path.to_string_lossy().into_owned().into()
}

/// `shutil.which(cmd, mode, path)`. Hermes never gives a `mode`.
fn which(args: &Args) -> Result<Option<String>> {
    let program = args.path(0, "cmd")?;
    let path = args
        .maybe_path(2, "path")?
        .map(|path| path.to_string_lossy().into_owned());
    let path = path
        .or_else(|| environ::get("PATH"))
        .unwrap_or_else(|| DEFAULT_PATH.to_owned());
    let found = which::which_in(program, Some(path), crate::os::getcwd()?).ok();
    Ok(found.map(|file| file.to_string_lossy().into_owned()))
}

/// Copies the rights of a file.
fn copy_mode(from: &FilePath, to: &FilePath) -> Result<()> {
    let mode = fs::metadata(from).at(from)?.mode();
    rustix::fs::chmod(to, Mode::from_raw_mode(mode & 0o7777)).at(to)
}

/// Copies the rights and the times of a file.
fn copy_stat(from: &FilePath, to: &FilePath) -> Result<()> {
    let old = fs::metadata(from).at(from)?;
    let time = |tv_sec, tv_nsec| Timespec { tv_sec, tv_nsec };
    let times = Timestamps {
        last_access: time(old.atime(), old.atime_nsec()),
        last_modification: time(old.mtime(), old.mtime_nsec()),
    };
    rustix::fs::utimensat(rustix::fs::CWD, to, &times, AtFlags::empty()).at(to)?;
    copy_mode(from, to)
}

/// The content only, as `shutil.copyfile`.
fn copy_file(from: &FilePath, to: &FilePath, follows: bool) -> Result<()> {
    let same = |a: &fs::Metadata, b: &fs::Metadata| (a.dev(), a.ino()) == (b.dev(), b.ino());
    let old = fs::metadata(from);
    if let (Ok(a), Ok(b)) = (&old, fs::metadata(to))
        && same(a, &b)
    {
        let text = format!(
            "{} and {} are the same file",
            text(from).repr(),
            text(to).repr()
        );
        return Err(Error::new("shutil:SameFileError", text));
    }
    if !follows && from.is_symlink() {
        let target = fs::read_link(from).at(from)?;
        return rustix::fs::symlink(&target, to).at(to);
    }
    if old.as_ref().is_ok_and(fs::Metadata::is_dir) {
        return Err(os_error(Errno::ISDIR.raw_os_error(), &[from]));
    }
    let mut input = fs::File::open(from).at(from)?;
    // `create` gives the same error as Python when the target is a folder.
    let mut output = fs::File::create(to).at(to)?;
    io::copy(&mut input, &mut output).map_err(|error| io_error(&error, &[from, to]))?;
    Ok(())
}

/// The file in a folder, when the target of a copy is a folder.
fn inside(from: &FilePath, to: PathBuf) -> PathBuf {
    match from.file_name() {
        Some(name) if to.is_dir() => to.join(name),
        _ => to,
    }
}

/// `copyfile`, `copy` and `copy2`. The answer is the target.
fn copy(args: &Args, keep: Option<fn(&FilePath, &FilePath) -> Result<()>>) -> Result<Val> {
    let (from, to) = (args.path(0, "src")?, args.path(1, "dst")?);
    let follows = args.flag(usize::MAX, "follow_symlinks", true);
    let target = if keep.is_some() {
        inside(&from, to.clone())
    } else {
        to.clone()
    };
    copy_file(&from, &target, follows)?;
    if let Some(keep) = keep
        && (follows || !from.is_symlink())
    {
        keep(&from, &target)?;
    }
    // The same object when nothing was added.
    Ok(if target == to {
        args.need(1, "dst")?.clone()
    } else {
        text(&target)
    })
}

/// `rmtree`. `tell` gets each thing that could not go, with the name of the function, and an error of it ends the work.
fn remove_tree(
    path: &FilePath,
    tell: &mut dyn FnMut(&'static str, &FilePath, Error) -> Result<()>,
) -> Result<()> {
    let kind = match fs::symlink_metadata(path) {
        Ok(file) => file.file_type(),
        Err(error) => return tell("lstat", path, io_error(&error, &[path])),
    };
    if kind.is_symlink() {
        // Python gives this error a text, and sets a field that hides the text.
        let error = Error::new("builtins:OSError", "Cannot call rmtree on a symbolic link")
            .with("filename", text(path))
            .with_text(format!("[Errno None] None: {}", text(path).repr()));
        return tell("islink", path, error);
    }
    remove_folder(path, tell)
}

fn remove_folder(
    path: &FilePath,
    tell: &mut dyn FnMut(&'static str, &FilePath, Error) -> Result<()>,
) -> Result<()> {
    match fs::read_dir(path) {
        Err(error) => tell("scandir", path, io_error(&error, &[path]))?,
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        tell("scandir", path, io_error(&error, &[path]))?;
                        continue;
                    }
                };
                let inside = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    remove_folder(&inside, tell)?;
                } else if let Err(error) = fs::remove_file(&inside) {
                    tell("unlink", &inside, io_error(&error, &[&inside]))?;
                }
            }
        }
    }
    match fs::remove_dir(path) {
        Err(error) => tell("rmdir", path, io_error(&error, &[path])),
        Ok(()) => Ok(()),
    }
}

/// Removes a folder with all that is in it, and does not mind what stays.
pub(crate) fn remove_quietly(path: &FilePath) {
    remove_tree(path, &mut |_, _, _| Ok(())).ok();
}

async fn rmtree(args: Args, world: &World) -> Result<()> {
    let path = args.path(0, "path")?;
    if args.flag(1, "ignore_errors", false) {
        return apart(move || {
            remove_quietly(&path);
            Ok(())
        })
        .await;
    }
    let (old, new) = (
        args.get(2, "onerror").cloned(),
        args.named("onexc").cloned(),
    );
    if old.is_none() && new.is_none() {
        return apart(move || remove_tree(&path, &mut |_, _, error| Err(error))).await;
    }
    // The handler can change the file and try it again itself, so the walk goes on behind it.
    let problems = apart(move || {
        let mut problems = Vec::new();
        remove_tree(&path, &mut |name, path, error| {
            problems.push((name, path.to_owned(), error));
            Ok(())
        })?;
        Ok(problems)
    })
    .await?;
    for (name, path, error) in problems {
        let function = world.name(&format!(
            "os:{}",
            if name == "islink" { "lstat" } else { name }
        ))?;
        let (handler, last) = match (&new, &old) {
            (Some(handler), _) => (handler, Val::from(error)),
            (None, Some(handler)) => {
                let class = world.name(error.class()).unwrap_or_default();
                (handler, Val::tuple([class, error.into(), Val::None]))
            }
            (None, None) => return Err(error),
        };
        world
            .run(handler, Args::new([function, text(&path), last]))
            .await?;
    }
    Ok(())
}

/// `shutil.ignore_patterns(*patterns)`: a function for `copytree`.
struct Ignore(Vec<String>);

impl Object for Ignore {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                let text = format!("'function' object has no attribute '{name}'");
                return Err(Error::new("builtins:AttributeError", text));
            }
            let names = world.items(args.need(1, "names")?).await?;
            let globs: Vec<_> = self.0.iter().map(|pattern| Glob::new(pattern)).collect();
            let is_bad = |name: &Val| {
                name.text()
                    .is_some_and(|name| globs.iter().any(|glob| glob.fits(name)))
            };
            let bad = names.into_iter().filter(is_bad);
            let bad = bad.map(|name| (name.into(), Val::None)).collect();
            Ok(Val::Set(Arc::new(ferrmes_objects::Set::new(bad, false))))
        })
    }
}

/// What `copytree` needs in each folder.
struct Tree<'a> {
    world: &'a World,
    ignore: Option<Val>,
    copy: Option<Val>,
    keeps_links: bool,
    skips_broken_links: bool,
    may_exist: bool,
}

impl Tree<'_> {
    async fn copy(&self, from: PathBuf, to: PathBuf) -> Result<()> {
        let entries = fs::read_dir(&from).at(&from)?;
        let entries: Vec<_> = entries.collect::<io::Result<_>>().at(&from)?;
        let names: Vec<Val> = entries
            .iter()
            .map(|entry| text(FilePath::new(&entry.file_name())))
            .collect();
        let ignored = match &self.ignore {
            None => Vec::new(),
            Some(ignore) => {
                let names = names.iter().cloned().collect();
                let ignored = self
                    .world
                    .run(ignore, Args::new([text(&from), names]))
                    .await?;
                World::items(self.world, &ignored).await?
            }
        };
        crate::os::make_all(&to, self.may_exist)?;
        let mut problems = Vec::new();
        for (entry, name) in entries.iter().zip(&names) {
            if ignored.iter().any(|ignored| ignored.is_equal(name)) {
                continue;
            }
            let (old, new) = (entry.path(), to.join(entry.file_name()));
            match self.one(&old, &new).await {
                Err(error) if error.class() == "shutil:Error" => {
                    let more = Val::from(error);
                    let more = self.world.get(&more, "args").await?;
                    if let Some(Val::List(more)) = self.world.items(&more).await?.first() {
                        problems.extend(more.items().iter().cloned());
                    }
                }
                Err(error) if is_os_error(self.world, &error) => {
                    problems.push(Val::tuple([text(&old), text(&new), error.text().into()]));
                }
                done => done?,
            }
        }
        if let Err(error) = copy_stat(&from, &to) {
            problems.push(Val::tuple([text(&from), text(&to), error.text().into()]));
        }
        if problems.is_empty() {
            return Ok(());
        }
        Err(Error::new(
            "shutil:Error",
            problems.into_iter().collect::<Val>(),
        ))
    }

    async fn one(&self, old: &FilePath, new: &FilePath) -> Result<()> {
        if old.is_symlink() {
            let target = fs::read_link(old).at(old)?;
            if self.keeps_links {
                return rustix::fs::symlink(&target, new).at(new);
            }
            if !old.exists() && self.skips_broken_links {
                return Ok(());
            }
        }
        if old.is_dir() {
            return Box::pin(self.copy(old.to_owned(), new.to_owned())).await;
        }
        if let Some(copy) = &self.copy {
            return self
                .world
                .run(copy, Args::new([text(old), text(new)]))
                .await
                .map(drop);
        }
        let (old, new) = (old.to_owned(), new.to_owned());
        apart(move || {
            copy_file(&old, &new, true)?;
            copy_stat(&old, &new)
        })
        .await
    }
}

fn is_os_error(world: &World, error: &Error) -> bool {
    world.comes_from(error.class(), "builtins:OSError")
}

async fn copytree(args: Args, world: &World) -> Result {
    let (from, to) = (args.path(0, "src")?, args.path(1, "dst")?);
    let tree = Tree {
        world,
        keeps_links: args.flag(2, "symlinks", false),
        ignore: args.get(3, "ignore").cloned(),
        copy: args.get(4, "copy_function").cloned(),
        skips_broken_links: args.flag(5, "ignore_dangling_symlinks", false),
        may_exist: args.flag(6, "dirs_exist_ok", false),
    };
    tree.copy(from, to).await?;
    Ok(args.need(1, "dst")?.clone())
}

/// `shutil.move`: a new name when that is possible, and a copy when the target is on another disk.
pub(crate) fn move_file(from: &FilePath, to: &FilePath) -> Result<PathBuf> {
    let mut target = to.to_owned();
    if to.is_dir() {
        let same = |a: &FilePath, b: &FilePath| matches!((fs::metadata(a), fs::metadata(b)), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()));
        if same(from, to) {
            fs::rename(from, to).map_err(|error| io_error(&error, &[from, to]))?;
            return Ok(target);
        }
        let name = from.to_string_lossy();
        let name = os_path::split(name.trim_end_matches('/')).1.to_owned();
        target = to.join(name);
        if target.symlink_metadata().is_ok() {
            let text = format!("Destination path {} already exists", text(&target).repr());
            return Err(Error::new("shutil:Error", text));
        }
    }
    match fs::rename(from, &target) {
        Ok(()) => return Ok(target),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Python looks at the source again for the copy, and its error names only the source.
            fs::symlink_metadata(from).at(from)?;
            return Err(io_error(&error, &[from, &target]));
        }
        Err(_) => {}
    }
    if from.is_symlink() {
        let link = fs::read_link(from).at(from)?;
        rustix::fs::symlink(&link, &target).at(&target)?;
        fs::remove_file(from).at(from)?;
    } else if from.is_dir() {
        copy_folder(from, &target)?;
        remove_tree(from, &mut |_, _, error| Err(error))?;
    } else {
        copy_file(from, &target, true)?;
        copy_stat(from, &target)?;
        fs::remove_file(from).at(from)?;
    }
    Ok(target)
}

/// A copy of a folder with its links, for a move.
fn copy_folder(from: &FilePath, to: &FilePath) -> Result<()> {
    crate::os::make_all(to, false)?;
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let (old, new) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().at(&old)?;
        if kind.is_symlink() {
            let target = fs::read_link(&old).at(&old)?;
            rustix::fs::symlink(&target, &new).at(&new)?;
        } else if kind.is_dir() {
            copy_folder(&old, &new)?;
        } else {
            copy_file(&old, &new, true)?;
            copy_stat(&old, &new)?;
        }
    }
    copy_stat(from, to)
}

fn move_path(args: &Args) -> Result<Val> {
    let (from, to) = (args.path(0, "src")?, args.path(1, "dst")?);
    let target = move_file(&from, &to)?;
    Ok(if target == to {
        args.need(1, "dst")?.clone()
    } else {
        text(&target)
    })
}

/// `shutil.disk_usage(path)`.
fn disk_usage(args: &Args) -> Result<Val> {
    let path = args.path(0, "path")?;
    let disk = rustix::fs::statvfs(&path).at(&path)?;
    let size = disk.f_frsize;
    let used = (disk.f_blocks - disk.f_bfree) * size;
    let sizes = [disk.f_blocks * size, used, disk.f_bavail * size];
    let names = &["total", "used", "free"];
    Ok(Val::object(Record::new(
        "shutil:usage",
        names,
        sizes.map(Val::from).to_vec(),
    )))
}

/// `os.statvfs(path)`.
fn statvfs(args: &Args) -> Result<Val> {
    let path = args.path(0, "path")?;
    let disk = rustix::fs::statvfs(&path).at(&path)?;
    let names = &[
        "f_bsize",
        "f_frsize",
        "f_blocks",
        "f_bfree",
        "f_bavail",
        "f_files",
        "f_ffree",
        "f_favail",
        "f_flag",
        "f_namemax",
    ];
    let values = [
        disk.f_bsize,
        disk.f_frsize,
        disk.f_blocks,
        disk.f_bfree,
        disk.f_bavail,
        disk.f_files,
        disk.f_ffree,
        disk.f_favail,
        disk.f_flag.bits(),
        disk.f_namemax,
    ];
    let values = values.map(Val::from).to_vec();
    Ok(Val::object(Record::new("os:statvfs_result", names, values)))
}

/// `shutil.get_terminal_size(fallback)`: the size that the environment or the terminal gives.
fn get_terminal_size(args: &Args) -> Result<Val> {
    let own = |name: &str| {
        let size = crate::environ::get(name)?.trim().parse::<u16>().ok()?;
        (size > 0).then_some(size)
    };
    let (columns, lines) = (own("COLUMNS"), own("LINES"));
    let real = rustix::termios::tcgetwinsize(rustix::stdio::stdout()).ok();
    let real =
        real.map(|size| [size.ws_col, size.ws_row].map(|size| Some(size).filter(|size| *size > 0)));
    let [real_columns, real_lines] = real.unwrap_or_default();
    let fallback = |place: usize, usual: u16| match args.get(0, "fallback") {
        Some(Val::Tuple(sizes)) => sizes.iter().nth(place).cloned().unwrap_or_default(),
        _ => usual.into(),
    };
    let columns = columns
        .or(real_columns)
        .map_or_else(|| fallback(0, 80), Val::from);
    let lines = lines
        .or(real_lines)
        .map_or_else(|| fallback(1, 24), Val::from);
    Ok(Val::object(Record::new(
        "os:terminal_size",
        &["columns", "lines"],
        vec![columns, lines],
    )))
}

/// `shutil.copyfileobj`: the two are file objects, also ones of Hermes.
async fn copyfileobj(args: Args, world: &World) -> Result<()> {
    let (from, to) = (args.need(0, "fsrc")?, args.need(1, "fdst")?);
    let length = args
        .whole(2, "length")?
        .filter(|length| *length != 0)
        .unwrap_or(256 * 1024);
    loop {
        let part = world.call(from, "read", Args::new([length.into()])).await?;
        if !part.is_true() {
            return Ok(());
        }
        world.call(to, "write", Args::new([part])).await?;
    }
}

pub(crate) static NAMES: Names = &[
    ("shutil:which", quick!(which)),
    ("shutil:rmtree", calls!(rmtree)),
    ("shutil:copyfile", slow!(|args: &Args| copy(args, None))),
    (
        "shutil:copy",
        slow!(|args: &Args| copy(args, Some(copy_mode))),
    ),
    (
        "shutil:copy2",
        slow!(|args: &Args| copy(args, Some(copy_stat))),
    ),
    (
        "shutil:copymode",
        quick!(|args: &Args| copy_mode(&args.path(0, "src")?, &args.path(1, "dst")?)),
    ),
    (
        "shutil:copystat",
        quick!(|args: &Args| copy_stat(&args.path(0, "src")?, &args.path(1, "dst")?)),
    ),
    ("shutil:copyfileobj", calls!(copyfileobj)),
    ("shutil:copytree", calls!(copytree)),
    ("shutil:move", slow!(move_path)),
    ("os:statvfs", quick!(statvfs)),
    ("shutil:disk_usage", quick!(disk_usage)),
    ("shutil:get_terminal_size", quick!(get_terminal_size)),
    (
        "shutil:ignore_patterns",
        quick!(|args: &Args| {
            let patterns = args.items.iter().filter_map(text_of).collect();
            Ok(Val::object(Ignore(patterns)))
        }),
    ),
    ("shutil:Error", Native::Error(&["builtins:OSError"])),
    ("shutil:SameFileError", Native::Error(&["shutil:Error"])),
    (
        "shutil:SpecialFileError",
        Native::Error(&["builtins:OSError"]),
    ),
];
