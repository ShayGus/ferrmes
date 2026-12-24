//! Writes files: a new file takes the place of the old one in one step. It is the writing part of `utils/files.py`.
//!
//! `tempfile` makes the new file. Its place, its owner and its rights are those that Hermes chooses.

use std::{
    borrow::Cow,
    fs,
    io::{self, ErrorKind, Write as _},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustix::{
    fs::{FlockOperation, flock},
    process::umask,
};
use serde_json::{Value, json};

use super::{
    folders::{failed, make},
    paths::{path, text},
};
use crate::{
    python::{NoValue, parse},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Bytes, Plain, Tuple},
    },
    step::{Step, except, named},
};

macro_rules! files {
    ($name:literal) => {
        concat!("utils.files:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(files!("preserve_file_mode"), |call, path: AnyPath| async move {
        Ok::<_, HermesError>(mode_of(&path.0))
    })
    .alone(),
    flow!(files!("preserve_file_owner"), |call, path: AnyPath| async move {
        Ok::<_, HermesError>(owner_of(&path.0).map(|(user, group)| Tuple { items: [user, group] }))
    })
    .alone(),
    flow!(
        files!("_restore_file_metadata"),
        |call, path: AnyPath, owner: Option<Tuple<[u32; 2]>>, mode: Option<u32>| async move {
            restore(&path.0, owner.map(|it| it.items.into()), mode);
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    flow!(
        files!("restore_file_owner"),
        |call, path: AnyPath, owner: Option<Tuple<[u32; 2]>>| async move {
            restore(&path.0, owner.map(|it| it.items.into()), None);
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    flow!(files!("restore_file_mode"), |call, path: AnyPath, mode: Option<u32>| async move {
        restore(&path.0, None, mode);
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(files!("default_new_file_mode"), |call| async { Ok::<_, HermesError>(mode_of_new()) })
        .alone(),
    flow!(files!("atomic_replace"), |call, tmp_path: AnyPath, target: AnyPath| async move {
        let near = Live::name(call, REPLACE);
        replace(&near, &text(&tmp_path.0), &text(&target.0)).await
    })
    .alone(),
    flow!(files!("_publish_path"), |call, target_str: String| async move {
        Ok::<_, HermesError>(landing(&target_str).into_owned())
    })
    .alone(),
    flow!(files!("mkstemp_beside"), |call, target: AnyPath| async move {
        let mut kinds = named(&Live::argument(call, "kw")).await?;
        let near = Live::name(call, "tempfile:mkstemp");
        let target = text(&target.0);
        let (stage, link) = stages(&target);
        kinds["dir"] = text(&stage).into();
        match except(near.call_named::<Value>("", (), kinds.clone()).await)? {
            Err(error) if error.is("builtins:PermissionError") && stage != link => {
                kinds["dir"] = text(&link).into();
                near.call_named("", (), kinds.clone()).await
            }
            made => made,
        }
    })
    .alone(),
    flow!(files!("probe_atomic_write"), |call, path: AnyPath, size: u64| async move {
        probe(&path.0, size).map_err(|error| failed(&error, &path.0))
    })
    .alone(),
    flow!(files!("fsync_directory"), |call, path: AnyPath| async move {
        sync_folder(&path.0);
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(files!("publish_new_file"), |call, temporary: AnyPath, path: AnyPath| async move {
        add(&temporary.0, &path.0).map_err(|error| failed(&error, &path.0))
    })
    .alone(),
    flow!(
        files!("unlink_files_older_than"),
        |call, directory: AnyPath, pattern: String, max_age_seconds: f64, now: Option<f64>| async move {
            let near = Live::name(call, "pathlib:Path");
            let folder = near.part_of("", [text(&directory.0)]).await?;
            let found = folder.part_of("glob", [pattern]).await?;
            let found: Vec<AnyPath> = match except(near.function("builtins:list", [&found]).await)? {
                Ok(found) => found,
                Err(error) if crate::step::is_a(&near, &error, &["builtins:OSError"]).await? => Vec::new(),
                Err(error) => return Err(error),
            };
            let now = now.map_or_else(seconds, |now| now);
            let is_old = |path: &AnyPath| {
                fs::metadata(&path.0).is_ok_and(|facts| {
                    let changed = facts.modified().map_or(0.0, since_start);
                    facts.is_file() && changed < now - max_age_seconds
                })
            };
            let removed = found.iter().filter(|path| is_old(path) && fs::remove_file(&path.0).is_ok());
            Ok::<_, HermesError>(removed.count())
        }
    )
    .alone(),
    flow!(files!("rmtree_readonly"), |call, path: AnyPath, ignore_errors: bool| async move {
        match remove_all(&path.0) {
            Err(error) if !ignore_errors => Err(failed(&error, &path.0)),
            _ => Ok(()),
        }
    })
    .alone(),
    flow!(
        files!("_mode_for_write"),
        |call, path: AnyPath, create_mode: Option<u32>, preserve: bool| async move {
            Ok::<_, HermesError>(mode_for(&path.0, create_mode, preserve))
        }
    )
    .alone(),
    flow!(
        files!("atomic_write_text"),
        |call, path: AnyPath, content: String, encoding: String, tmp_prefix: String, preserve_mode: bool, create_mode: Option<u32>, mode: Option<u32>, fsync_dir: bool| async move {
            let near = Live::name(call, REPLACE);
            let content = if ["utf-8", "utf8"].contains(&encoding.to_lowercase().as_str()) {
                content.into_bytes()
            } else {
                near.other("builtins:str").call::<Bytes>("encode", (content, encoding)).await?.0
            };
            let write = Write {
                prefix: &tmp_prefix,
                mode: mode.or_else(|| mode_for(&path.0, create_mode, preserve_mode)),
                keep_owner: preserve_mode,
                sync_folder: fsync_dir,
            };
            write.all(&near, &path.0, &content).await
        }
    )
    .alone(),
    flow!(
        files!("atomic_write_bytes"),
        |call, path: AnyPath, content: Bytes, tmp_prefix: String, mode: Option<u32>, fsync_dir: bool, preserve_owner: bool| async move {
            let write = Write {
                prefix: &tmp_prefix,
                mode: mode.or_else(|| mode_of(&path.0)),
                keep_owner: preserve_owner,
                sync_folder: fsync_dir,
            };
            write.all(&Live::name(call, REPLACE), &path.0, &content.0).await
        }
    )
    .alone(),
    flow!(
        files!("atomic_json_write"),
        |call, path: AnyPath, indent: Option<i64>, mode: Option<u32>, ensure_ascii: bool, fsync_dir: bool| async move {
            let near = Live::name(call, REPLACE);
            let mut kinds = named(&Live::argument(call, "dump_kwargs")).await?;
            kinds["indent"] = json!(indent);
            kinds["ensure_ascii"] = ensure_ascii.into();
            let data = Live::argument(call, "data");
            let content = json_of(&near, &data, kinds);
            let prefix = format!(".{}_", stem(&path.0));
            let write = Write {
                prefix: &prefix,
                mode: mode.or_else(|| mode_of(&path.0)),
                keep_owner: true,
                sync_folder: fsync_dir,
            };
            write.later(&near, &path.0, content).await
        }
    )
    .alone(),
    flow!(files!("read_json_or_empty"), |call, path: AnyPath| async move {
        let near = Live::name(call, "json:loads");
        let Some(content) = fs::read(&path.0).ok().and_then(|raw| String::from_utf8(raw).ok()) else {
            return Ok(json!({}));
        };
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        match parse(content) {
            Ok(value) if value.is_object() => Ok(json!(Plain(value))),
            Ok(_) | Err(NoValue::Broken) => Ok(json!({})),
            Err(NoValue::OnlyPython) => match except(near.part_of("", [content]).await)? {
                Ok(value) if value.is_one_of(&["builtins:dict"]).await? => Ok(json!(value)),
                _ => Ok::<_, HermesError>(json!({})),
            },
        }
    })
    .alone(),
    flow!(
        files!("warn_if_credential_file_broadly_readable"),
        |call, path: AnyPath, label: String| async move {
            let Some(mode) = mode_of(&path.0).filter(|mode| mode & 0o044 != 0) else {
                return Ok(false);
            };
            let near = Live::name(call, files!("logger"));
            let log = Live::optional(call, "log").unwrap_or(near);
            let label = if label.is_empty() { label } else { format!("{label} ") };
            let name = path.0.file_name().unwrap_or_default().to_string_lossy();
            let line = "%s%s is group/world-readable (mode 0%o) and contains secrets. Run: chmod 600 %s";
            log.call::<()>("warning", (line, label, name, mode, text(&path.0))).await?;
            Ok::<_, HermesError>(true)
        }
    )
    .alone(),
];

const REPLACE: &str = "os:replace";

fn seconds() -> f64 {
    since_start(SystemTime::now())
}

fn since_start(time: SystemTime) -> f64 {
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap_or(Duration::ZERO).as_secs_f64()
}

/// The rights of a file. `None` when there is no file.
pub(crate) fn mode_of(path: &Path) -> Option<u32> {
    fs::metadata(path).ok().map(|facts| facts.mode() & 0o7777)
}

fn owner_of(path: &Path) -> Option<(u32, u32)> {
    fs::metadata(path)
        .ok()
        .map(|facts| (facts.uid(), facts.gid()))
}

/// Without the right to do it, the file stays as it is.
fn restore(path: &Path, owner: Option<(u32, u32)>, mode: Option<u32>) {
    if let Some((user, group)) = owner {
        chown(path, Some(user), Some(group)).ok();
    }
    if let Some(mode) = mode {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).ok();
    }
}

/// The rights that a new file gets from the system.
fn mode_of_new() -> Option<u32> {
    let now = umask(rustix::fs::Mode::from_raw_mode(0o077));
    umask(now);
    Some(0o666 & !now.as_raw_mode())
}

pub(crate) fn mode_for(path: &Path, new: Option<u32>, keep: bool) -> Option<u32> {
    let known = if keep { mode_of(path) } else { None };
    if known.is_some() || path.exists() {
        known
    } else {
        new
    }
}

/// The name of the file without its last ending.
pub(crate) fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// A link stays a link: the file behind it gets the new content.
fn landing(target: &str) -> Cow<'_, str> {
    let path = Path::new(target);
    if path.is_symlink() {
        text(&super::paths::real(path)).into()
    } else {
        target.into()
    }
}

/// The folder of the file, and the folder of the name that leads to it.
fn stages(target: &str) -> (PathBuf, PathBuf) {
    let folder = |file: &str| {
        let folder = Path::new(file)
            .parent()
            .filter(|it| !it.as_os_str().is_empty());
        folder.map(Path::to_owned)
    };
    let link = folder(target).unwrap_or_else(|| PathBuf::from("."));
    (
        folder(&landing(target)).unwrap_or_else(|| link.clone()),
        link,
    )
}

/// Puts a file in the place of another one. It says where the file is now.
pub(crate) async fn replace(near: &Live<'_>, new: &str, target: &str) -> Step<String> {
    let place = landing(target).into_owned();
    match except(near.other(REPLACE).call::<Value>("", (new, &place)).await)? {
        Ok(_) => Ok(place),
        Err(error) => {
            let code = error.field("errno").as_i64().unwrap_or_default();
            let name = match i32::try_from(code) {
                Ok(nix::libc::EXDEV) => "EXDEV",
                Ok(nix::libc::EBUSY) => "EBUSY",
                _ => return Err(error),
            };
            let line = "atomic_replace: %s -> %s failed with %s; falling back to %s";
            let logger = near.other(files!("logger"));
            logger
                .call::<()>("debug", (line, new, &place, name, "copy"))
                .await?;
            copy(Path::new(new), Path::new(&place))
                .map_err(|error| failed(&error, Path::new(&place)))?;
            Ok(place)
        }
    }
}

/// On another disk, the content goes over with a copy.
fn copy(new: &Path, place: &Path) -> io::Result<()> {
    let facts = fs::metadata(new)?;
    fs::write(place, fs::read(new)?)?;
    fs::set_permissions(place, facts.permissions()).ok();
    if let Ok(file) = fs::File::open(place) {
        file.set_modified(facts.modified()?).ok();
        file.sync_all().ok();
    }
    fs::remove_file(new)
}

fn sync_folder(path: &Path) {
    if let Ok(folder) = fs::File::open(path)
        && path.is_dir()
    {
        folder.sync_all().ok();
    }
}

fn new_beside(target: &Path, prefix: &str) -> io::Result<tempfile::NamedTempFile> {
    let (stage, link) = stages(&text(target));
    let make = |folder: &Path| {
        tempfile::Builder::new()
            .prefix(prefix)
            .suffix(".tmp")
            .rand_bytes(8)
            .tempfile_in(folder)
    };
    match make(&stage) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied && stage != link => make(&link),
        made => made,
    }
}

/// Whether the disk has room for the file and as much more.
fn probe(path: &Path, more: u64) -> io::Result<()> {
    if !path.parent().is_some_and(Path::is_dir) {
        return Ok(());
    }
    let size = fs::metadata(path).map_or(0, |facts| facts.len()) + more;
    let mut file = new_beside(path, &format!(".{}_", stem(path)))?;
    io::copy(&mut io::Read::take(io::repeat(0), size), &mut file)?;
    file.as_file().sync_all()
}

/// Gives a file its name, but only when no file has it.
fn add(new: &Path, path: &Path) -> io::Result<bool> {
    let lock = path.with_file_name(format!(
        "{}.lock",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(lock)?;
    flock(&lock, FlockOperation::LockExclusive)?;
    if path.exists() {
        return Ok(false);
    }
    fs::rename(new, path)?;
    sync_folder(path.parent().unwrap_or(Path::new(".")));
    Ok(true)
}

/// Removes a folder with all in it, also when a file in it is only for reading.
fn remove_all(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_symlink() {
        return Err(io::Error::other("Cannot call rmtree on a symbolic link"));
    }
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            open_folders(path);
            fs::remove_dir_all(path)
        }
        done => done,
    }
}

fn open_folders(folder: &Path) {
    if let Some(mode) = mode_of(folder) {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode | 0o300)).ok();
    }
    let parts = fs::read_dir(folder).into_iter().flatten().flatten();
    for part in parts.filter(|part| part.file_type().is_ok_and(|kind| kind.is_dir())) {
        open_folders(&part.path());
    }
}

/// The JSON of an object. When a text in it is not a whole text, it has only signs of ASCII.
/// It is `utils.files:_dump_json` of Hermes.
async fn json_of(near: &Live<'_>, data: &Live<'_>, mut kinds: Value) -> Step<Vec<u8>> {
    let dumps = near.other("json:dumps");
    let text = match except(dumps.call_named::<String>("", [data], kinds.clone()).await)? {
        Err(_) if kinds["ensure_ascii"] == false => {
            kinds["ensure_ascii"] = true.into();
            dumps.call_named("", [data], kinds.clone()).await?
        }
        text => text?,
    };
    Ok(text.into_bytes())
}

/// How to write a file. It is `utils.files:_atomic_write` of Hermes.
pub(crate) struct Write<'t> {
    pub(crate) prefix: &'t str,
    pub(crate) mode: Option<u32>,
    pub(crate) keep_owner: bool,
    pub(crate) sync_folder: bool,
}

impl Write<'_> {
    pub(crate) async fn all(&self, near: &Live<'_>, path: &Path, content: &[u8]) -> Step<()> {
        self.later(near, path, async { Ok(content) }).await
    }

    /// Writes a content that comes only after the folder is there.
    async fn later(
        &self,
        near: &Live<'_>,
        given: &Path,
        content: impl Future<Output = Step<impl AsRef<[u8]>>>,
    ) -> Step<()> {
        let is = |error: io::Error| failed(&error, given);
        make(near, given.parent().unwrap_or(&path("."))).await?;
        let mode = self
            .mode
            .or_else(|| if given.exists() { None } else { mode_of_new() });
        let owner = if self.keep_owner {
            owner_of(given)
        } else {
            None
        };
        let mut file = new_beside(given, self.prefix).map_err(is)?;
        if let Some(mode) = mode {
            file.as_file()
                .set_permissions(fs::Permissions::from_mode(mode))
                .map_err(is)?;
        }
        let content = content.await?;
        file.write_all(content.as_ref())
            .and_then(|()| file.as_file().sync_all())
            .map_err(is)?;
        let mut new = file.into_temp_path();
        let place = replace(near, &text(&new), &text(given)).await?;
        new.disable_cleanup(true);
        restore(Path::new(&place), owner, mode);
        if self.sync_folder {
            sync_folder(Path::new(&place).parent().unwrap_or(Path::new(".")));
        }
        Ok(())
    }
}

/// Gives a file a new content, and nothing else.
pub(crate) async fn put_new(
    near: &Live<'_>,
    path: &Path,
    prefix: &str,
    content: &[u8],
) -> Step<()> {
    let is = |error: io::Error| failed(&error, path);
    let mut file = new_beside(path, prefix).map_err(is)?;
    file.write_all(content)
        .and_then(|()| file.as_file().sync_all())
        .map_err(is)?;
    let mut new = file.into_temp_path();
    replace(near, &text(&new), &text(path)).await?;
    new.disable_cleanup(true);
    Ok(())
}
