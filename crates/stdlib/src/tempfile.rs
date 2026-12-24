//! `tempfile`.

use std::{
    fs::Permissions,
    io,
    os::{fd::OwnedFd, unix::fs::PermissionsExt},
    path::{Path as FilePath, PathBuf},
};

use tempfile::Builder;

use crate::{
    descriptors, environ,
    io::{File, Options},
    os, os_path,
    prelude::*,
    shutil,
};

/// `tempfile.gettempdir()`: the first folder where a file can be made.
pub(crate) fn folder() -> Result<PathBuf> {
    static KNOWN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    if let Some(known) = KNOWN.get() {
        return Ok(known.clone());
    }
    let named = ["TMPDIR", "TEMP", "TMP"]
        .into_iter()
        .filter_map(environ::get);
    let named = named.filter(|folder| !folder.is_empty());
    let usual = ["/tmp", "/var/tmp", "/usr/tmp"].map(str::to_owned);
    let mut all: Vec<_> = named.chain(usual).collect();
    all.push(os::getcwd()?);
    for folder in &all {
        let folder = PathBuf::from(os_path::abspath(folder)?);
        if tempfile::tempfile_in(&folder).is_ok() {
            return Ok(KNOWN.get_or_init(|| folder).clone());
        }
    }
    let text = format!(
        "No usable temporary directory found in {}",
        all.into_iter().collect::<Val>().repr()
    );
    Err(Error::new("builtins:FileNotFoundError", text))
}

/// Where a new file goes, and how its name begins and ends.
struct Place {
    folder: PathBuf,
    prefix: String,
    suffix: String,
}

impl Place {
    fn of(args: &Args, first: usize) -> Result<Self> {
        let text = |place: usize, name: &str| {
            let text = args.maybe_path(first + place, name)?;
            Ok(text.map(|text| text.to_string_lossy().into_owned()))
        };
        let folder = match text(2, "dir")? {
            Some(folder) => folder.into(),
            None => folder()?,
        };
        Ok(Self {
            folder,
            suffix: text(0, "suffix")?.unwrap_or_default(),
            prefix: text(1, "prefix")?.unwrap_or_else(|| "tmp".to_owned()),
        })
    }

    /// Tries new names until one is free. The names have eight letters, as in Python.
    fn make<T>(&self, make: impl Fn(&Builder<'_, '_>, &FilePath) -> io::Result<T>) -> Result<T> {
        let mut builder = Builder::new();
        builder
            .prefix(&self.prefix)
            .suffix(&self.suffix)
            .rand_bytes(8);
        let folder = os_path::abspath(&self.folder.to_string_lossy())?;
        make(&builder, FilePath::new(&folder)).map_err(|error| {
            // The crate has the name of the new file only in its text.
            let number = io_number(&error);
            number.map_or_else(
                || io_error(&error, &[]),
                |number| os_error(number, &[&self.folder]),
            )
        })
    }

    fn file(&self) -> Result<(PathBuf, OwnedFd)> {
        let file = self.make(|builder, folder| builder.tempfile_in(folder))?;
        let (file, path) = file.keep().map_err(|error| io_error(&error.error, &[]))?;
        Ok((path, file.into()))
    }

    fn folder(&self) -> Result<PathBuf> {
        self.make(|builder, folder| {
            let mut builder = builder.clone();
            Ok(builder
                .permissions(Permissions::from_mode(0o700))
                .tempdir_in(folder)?
                .keep())
        })
    }
}

/// The number of the system in an error of the crate.
fn io_number(error: &io::Error) -> Option<i32> {
    let mut source = Some(error as &dyn std::error::Error);
    while let Some(error) = source {
        if let Some(number) = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::raw_os_error)
        {
            return Some(number);
        }
        source = error.source();
    }
    None
}

fn shown(path: &FilePath) -> Val {
    path.to_string_lossy().into_owned().into()
}

fn mkstemp(args: &Args) -> Result<Val> {
    let (path, file) = Place::of(args, 0)?.file()?;
    Ok(Val::tuple([descriptors::keep(file).into(), shown(&path)]))
}

/// `tempfile.NamedTemporaryFile(mode, buffering, encoding, newline, suffix, prefix, dir, delete)`.
fn named_file(args: &Args) -> Result<Val> {
    let mut given = args.clone();
    // `newline` comes before the names here, and `errors` has only a name.
    if given.items.len() > 3 {
        let newline = given.items[3].clone();
        given.items.truncate(3);
        given.named.push(("newline".to_owned(), newline));
    }
    let options = Options::with_default(&given, 0, "w+b")?;
    let (path, file) = Place::of(args, 4)?.file()?;
    let file = File::new(Arc::new(file), shown(&path), &options);
    let is_kept = !args.flag(7, "delete", true) || !args.flag(usize::MAX, "delete_on_close", true);
    Ok(Val::object(if is_kept {
        file
    } else {
        file.remove_at_end(path)
    }))
}

/// `tempfile.TemporaryFile`: the same without a name in the folder.
fn temporary_file(args: &Args) -> Result<Val> {
    let options = Options::with_default(args, 0, "w+b")?;
    let file = Place::of(args, 4)?.make(|_, folder| tempfile::tempfile_in(folder))?;
    let file = Arc::new(OwnedFd::from(file));
    let name = descriptors::publish(&file);
    Ok(Val::object(File::new(file, name.into(), &options)))
}

/// `tempfile.TemporaryDirectory`. The folder goes with the scope, with `cleanup`, or with the object.
struct Folder {
    path: PathBuf,
    is_kept: bool,
    is_gone: Mutex<bool>,
}

impl Folder {
    fn remove(&self) {
        let mut is_gone = lock(&self.is_gone);
        if !*is_gone && !self.is_kept {
            shutil::remove_quietly(&self.path);
        }
        *is_gone = true;
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.remove();
    }
}

impl Object for Folder {
    fn class(&self) -> &'static str {
        "tempfile:TemporaryDirectory"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "name").then(|| shown(&self.path))
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<TemporaryDirectory {}>", shown(&self.path).repr()))
    }
}

fn temporary_folder(args: &Args) -> Result<Val> {
    Ok(Val::object(Folder {
        path: Place::of(args, 0)?.folder()?,
        is_kept: !args.flag(usize::MAX, "delete", true),
        is_gone: Mutex::new(false),
    }))
}

fn clean(args: &Args) -> Result<()> {
    args.me::<Folder>()?.remove();
    Ok(())
}

/// `tempfile.mktemp`: only a name.
fn mktemp(args: &Args) -> Result<Val> {
    let place = Place::of(args, 0)?;
    let named = place.make(|builder, folder| {
        builder.make_in(folder, |path| {
            if path.symlink_metadata().is_ok() {
                Err(io::ErrorKind::AlreadyExists.into())
            } else {
                Ok(())
            }
        })
    });
    Ok(shown(
        &named?
            .into_temp_path()
            .keep()
            .map_err(|error| io_error(&error.error, &[]))?,
    ))
}

pub(crate) static NAMES: Names = &[
    (
        "tempfile:gettempdir",
        quick!(|_: &Args| Ok(shown(&folder()?))),
    ),
    ("tempfile:gettempprefix", quick!(|_: &Args| Ok("tmp"))),
    ("tempfile:mkstemp", quick!(mkstemp)),
    (
        "tempfile:mkdtemp",
        quick!(|args: &Args| Ok(shown(&Place::of(args, 0)?.folder()?))),
    ),
    ("tempfile:mktemp", quick!(mktemp)),
    ("tempfile:NamedTemporaryFile", quick!(named_file)),
    ("tempfile:TemporaryFile", quick!(temporary_file)),
    (
        "tempfile:TemporaryDirectory",
        class!(&[], quickly!(temporary_folder)),
    ),
    (
        "tempfile:TemporaryDirectory.__enter__",
        quick!(|args: &Args| Ok(shown(&args.me::<Folder>()?.path))),
    ),
    ("tempfile:TemporaryDirectory.__exit__", slow!(clean)),
    ("tempfile:TemporaryDirectory.cleanup", slow!(clean)),
];
