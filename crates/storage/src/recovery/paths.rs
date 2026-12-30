//! The files that a recovery reads, copies and makes.

use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read as _},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

use serde::Serialize;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use crate::{
    files::{beside, live::try_with_closed_file},
    hermes_format::{path_text, show_path},
};

use super::{RecoveryError, Watch};

/// The database, and the files that `SQLite` can have beside it.
const SUFFIXES: [&str; 4] = ["", "-wal", "-shm", "-journal"];
const LEAST_HEADROOM: u64 = 256 * 1024 * 1024;
const LINKS: usize = 40;
/// The person waits for the copy of so many bytes after a wish to stop.
const COPIED_AT_ONCE: u64 = 64 * 1024 * 1024;

/// Where the work happens. No path has a link, and the output does not exist.
#[derive(Debug)]
pub(super) struct Paths {
    pub(super) source: PathBuf,
    pub(super) output: Option<PathBuf>,
    pub(super) work: PathBuf,
}

impl Paths {
    pub(super) fn check(
        source: &Path,
        output: Option<&Path>,
        work: Option<&Path>,
    ) -> Result<Self, RecoveryError> {
        let source = resolve(source)?;
        if !source.is_file() {
            return Err(refused(format!(
                "Source is not a file: {}",
                show_path(&source)
            )));
        }
        let output = output.map(new_file).transpose()?;
        if let Some(output) = &output {
            check_output(&source, output)?;
        }
        let work = match (work, &output) {
            (Some(work), _) => resolve(work)?,
            (None, Some(output)) => folder(output),
            (None, None) => folder(&source),
        };
        if !work.is_dir() {
            return Err(refused(format!(
                "Recovery work directory is not a directory: {}",
                show_path(&work)
            )));
        }
        Ok(Self {
            source,
            output,
            work,
        })
    }
}

fn check_output(source: &Path, output: &Path) -> Result<(), RecoveryError> {
    let target = crate::files::resolved(output);
    if SUFFIXES
        .iter()
        .any(|suffix| crate::files::resolved(&beside(source, suffix)) == target)
    {
        return Err(refused(
            "The recovery output must not be the source database or one of its journal sidecars.",
        ));
    }
    for suffix in SUFFIXES {
        let path = beside(output, suffix);
        if fs::symlink_metadata(&path).is_ok() {
            return Err(refused(format!(
                "Refusing to overwrite existing recovery output: {}",
                show_path(&path)
            )));
        }
    }
    Ok(())
}

pub(super) fn refused(text: impl Into<String>) -> RecoveryError {
    RecoveryError::Refused(text.into())
}

fn folder(path: &Path) -> PathBuf {
    crate::files::folder_of(path).to_owned()
}

/// The path of a file that does not exist yet. Its folder must exist.
pub(super) fn new_file(path: &Path) -> Result<PathBuf, RecoveryError> {
    let path = with_user_home(path);
    let name = path.file_name().unwrap_or(OsStr::new(""));
    Ok(resolve(&folder(&path))?.join(name))
}

/// The path with the home of the user in the place of `~`.
#[must_use]
pub fn with_user_home(path: &Path) -> PathBuf {
    match (path.strip_prefix("~"), std::env::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_owned(),
    }
}

/// `Path.resolve(strict=True)`: the error names the first part that is missing, and not the complete path.
fn resolve(path: &Path) -> Result<PathBuf, RecoveryError> {
    let path = with_user_home(path);
    let failed = |path: &Path, source| RecoveryError::File {
        path: path.to_owned(),
        source,
    };
    let start = std::path::absolute(&path).map_err(|error| failed(&path, error))?;
    let mut found = PathBuf::new();
    let mut rest: Vec<_> = parts(&start);
    let mut links = 0;
    while let Some(part) = rest.pop() {
        if part == ".." {
            found.pop();
            continue;
        }
        found.push(&part);
        let info = fs::symlink_metadata(&found).map_err(|error| failed(&found, error))?;
        if !info.is_symlink() {
            if !rest.is_empty() && !info.is_dir() {
                return Err(failed(&found, rustix::io::Errno::NOTDIR.into()));
            }
            continue;
        }
        links += 1;
        if links > LINKS {
            let error = io::Error::from(rustix::io::Errno::LOOP);
            return Err(failed(&found, error));
        }
        let target = fs::read_link(&found).map_err(|error| failed(&found, error))?;
        found.pop();
        rest.extend(parts(&target));
    }
    Ok(found)
}

/// The last part comes first.
fn parts(path: &Path) -> Vec<std::ffi::OsString> {
    path.components()
        .rev()
        .filter(|part| *part != Component::CurDir)
        .map(|part| part.as_os_str().to_owned())
        .collect()
}

/// The size and the time of one file of the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Mark {
    size: u64,
    mtime_ns: i64,
}

/// What tells whether somebody changed the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(super) struct Fingerprint(std::collections::BTreeMap<&'static str, Mark>);

impl Fingerprint {
    pub(super) fn of(source: &Path) -> Result<Self, RecoveryError> {
        let mut marks = std::collections::BTreeMap::new();
        for suffix in SUFFIXES {
            let path = beside(source, suffix);
            if !path.exists() {
                continue;
            }
            let info = fs::metadata(&path).map_err(|source| RecoveryError::File {
                path: path.clone(),
                source,
            })?;
            let mtime_ns = info.mtime() * 1_000_000_000 + info.mtime_nsec();
            let name = if suffix.is_empty() { "main" } else { suffix };
            marks.insert(
                name,
                Mark {
                    size: info.len(),
                    mtime_ns,
                },
            );
        }
        Ok(Self(marks))
    }

    fn size(&self) -> u64 {
        self.0.values().map(|mark| mark.size).sum()
    }
}

/// The numbers of a check of the disk, for the report.
pub(super) fn check_space(paths: &Paths, sizes: &Fingerprint) -> Result<Value, RecoveryError> {
    let source = sizes.size();
    let output_folder = paths.output.as_deref().map(folder);
    // The new file is usually much smaller, but nobody knows it before the work.
    let output = if output_folder.is_some() { source } else { 0 };
    let headroom = LEAST_HEADROOM.max((source + output) / 20);
    let work = &paths.work;
    let free = free_space(work)?;
    let mut report = json!({
        "source_bundle_bytes": source,
        "estimated_output_bytes": output,
        "headroom_bytes": headroom,
        "work_dir": text(work),
        "work_dir_free_bytes": free,
    });
    let mut add = |facts: Map<String, Value>| {
        if let Some(report) = report.as_object_mut() {
            report.extend(facts);
        }
    };
    let other = output_folder.filter(|folder| !is_same_disk(work, folder));
    let Some(other) = other else {
        let needed = source + output + headroom;
        add(facts(
            &json!({"shared_filesystem": true, "work_dir_required_bytes": needed}),
        ));
        if free < needed {
            return Err(refused(format!(
                "Not enough free disk space for a safe recovery copy: {} available at {}, {} required ({} source bundle \
                 + {} output allowance + {} headroom). Use --work-dir or --output on a filesystem with more free space.",
                show_size(free),
                show_path(work),
                show_size(needed),
                show_size(source),
                show_size(output),
                show_size(headroom)
            )));
        }
        return Ok(report);
    };
    let other_free = free_space(&other)?;
    let (work_needs, other_needs) = (source + headroom, output + headroom);
    add(facts(&json!({
        "shared_filesystem": false,
        "work_dir_required_bytes": work_needs,
        "output_dir": text(&other),
        "output_dir_free_bytes": other_free,
        "output_dir_required_bytes": other_needs,
    })));
    let short: Vec<_> = [(work, free, work_needs), (&other, other_free, other_needs)]
        .into_iter()
        .filter(|(_, free, needed)| free < needed)
        .map(|(path, free, needed)| {
            let (free, needed) = (show_size(free), show_size(needed));
            format!("{}: {free} available, {needed} required", show_path(path))
        })
        .collect();
    if short.is_empty() {
        return Ok(report);
    }
    Err(refused(format!(
        "Not enough free disk space for safe recovery: {}. Choose work/output filesystems with more free space.",
        short.join("; ")
    )))
}

pub(super) fn facts(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// A path in the report. JSON has no form for a byte that is no text.
pub(super) fn text(path: &Path) -> String {
    path_text(path).to_string_lossy().into_owned()
}

fn free_space(folder: &Path) -> Result<u64, RecoveryError> {
    let space = rustix::fs::statvfs(folder).map_err(|error| RecoveryError::File {
        path: folder.to_owned(),
        source: error.into(),
    })?;
    Ok(space.f_bavail.saturating_mul(space.f_frsize))
}

fn is_same_disk(one: &Path, other: &Path) -> bool {
    match (fs::metadata(one), fs::metadata(other)) {
        (Ok(one), Ok(other)) => one.dev() == other.dev(),
        // Without numbers of the disks, Python compares the drives, and only Windows has more than one.
        _ => true,
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the text shows one digit after the point"
)]
fn show_size(bytes: u64) -> String {
    let mut amount = bytes as f64;
    for unit in ["B", "KiB", "MiB", "GiB"] {
        if amount < 1024.0 {
            return format!("{amount:.1} {unit}");
        }
        amount /= 1024.0;
    }
    format!("{amount:.1} TiB")
}

/// A private copy of the source. It goes away with its folder.
#[derive(Debug)]
pub(super) struct Snapshot {
    pub(super) folder: TempDir,
    pub(super) path: PathBuf,
    /// The names of the files that were there.
    pub(super) files: Vec<String>,
}

/// As `fs::copy`, but the caller can end it. The outer error is one of a file.
fn copy(from: &Path, to: &Path, watch: &Watch<'_>) -> io::Result<Result<(), RecoveryError>> {
    let source = File::open(from)?;
    let mut target = File::create_new(to)?;
    loop {
        if let Err(stopped) = watch.show(None) {
            return Ok(Err(stopped));
        }
        if io::copy(&mut (&source).take(COPIED_AT_ONCE), &mut target)? == 0 {
            target.set_permissions(source.metadata()?.permissions())?;
            return Ok(Ok(()));
        }
    }
}

impl Snapshot {
    /// `SQLite` never opens the source itself, because even a read can change it.
    pub(super) fn take(
        paths: &Paths,
        before: &Fingerprint,
        watch: &Watch<'_>,
    ) -> Result<Self, RecoveryError> {
        let source = &paths.source;
        let folder = tempfile::Builder::new()
            .prefix("hermes-session-recovery-")
            .tempdir_in(&paths.work)
            .map_err(|source| RecoveryError::File {
                path: paths.work.clone(),
                source,
            })?;
        let path = folder.path().join(source.file_name().unwrap_or_default());
        let mut files = Vec::new();
        let copied = try_with_closed_file(source, || {
            for suffix in SUFFIXES {
                let (from, to) = (beside(source, suffix), beside(&path, suffix));
                if from.exists() {
                    if let Err(stopped) = copy(&from, &to, watch)? {
                        return Ok(Err(stopped));
                    }
                    files.push(text(Path::new(to.file_name().unwrap_or_default())));
                }
            }
            Ok(Ok(()))
        });
        match copied {
            Some(copied) => copied.map_err(|error| RecoveryError::File {
                path: source.clone(),
                source: error,
            })??,
            None => {
                return Err(refused(format!(
                    "Refusing to snapshot {}: a connection to it is still open in this process, and raw file access \
                     would cancel that connection's POSIX advisory locks. Close all database handles (stop the \
                     gateway/dashboard) and retry.",
                    show_path(source)
                )));
            }
        }
        if Fingerprint::of(source)? != *before {
            return Err(refused(
                "The source database bundle changed while it was being copied. Stop every ferrmes process using this \
                 profile and retry. This includes the interactive `hermes` CLI session this command may have been \
                 launched from: a running parent CLI writes session bookkeeping (compression ticks, context tracking) \
                 to state.db in the background and counts as a ferrmes process even after the gateway is stopped. Run \
                 the recovery from a fresh shell with no `hermes` session open, or point --source at an immutable \
                 snapshot copy of the database.",
            ));
        }
        Ok(Self {
            folder,
            path,
            files,
        })
    }
}
