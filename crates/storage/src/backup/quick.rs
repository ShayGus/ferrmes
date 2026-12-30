//! A quick copy of the files that a Hermes home cannot make again.
//!
//! The files, the texts and the log lines are those of `create_quick_snapshot` in `hermes_cli/backup.py` of Hermes (MIT,
//! see `test-kit/HERMES-LICENSE`).

use std::{
    ffi::OsStr,
    fs::{self, DirBuilder, File, FileTimes, OpenOptions, Permissions, TryLockError},
    io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process, thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use ferrmes_types::{Json, JsonObject};
use rustix::io::Errno;
use tracing::{error, info, warn};

use super::{BackupAdmin, WAIT, at_file};
use crate::{
    StoreError,
    files::header::NoDatabase,
    hermes_format::{os_error, show_path},
};

const LOG: &str = "hermes_cli.backup";
const FOLDER: &str = "state-snapshots";
const KEEP: usize = 20;
/// How long a snapshot waits for the backup of another program.
const WAIT_FOR_TURN: Duration = Duration::from_millis(250);
const PAUSE: Duration = Duration::from_millis(50);
const ONLY_OWNER: u32 = 0o600;
const ONLY_OWNER_FOLDER: u32 = 0o700;
const PLACES: [&str; 20] = [
    "state.db",
    "config.yaml",
    ".env",
    "auth.json",
    "cron/jobs.json",
    "cron/executions.db",
    "gateway_state.json",
    "channel_directory.json",
    "channel_aliases.json",
    "processes.json",
    "gateway/discord_message_recovery.db",
    "projects.db",
    "response_store.db",
    "memory_store.db",
    "verification_evidence.db",
    "kanban.db",
    "kanban/boards",
    "pairing",
    "platforms/pairing",
    "feishu_comment_pairing.json",
];

/// What a snapshot did.
#[derive(Debug, Default)]
pub struct QuickSnapshot {
    /// The name of its folder in `state-snapshots`. There is none if the home has nothing to copy, or if no copy worked.
    pub id: Option<String>,
    /// What the person must know about files without a copy.
    pub warnings: Vec<String>,
}

/// Copies the settings, the databases and the pairings of a home into a new folder, and removes the oldest of more than
/// 20 snapshots.
///
/// # Errors
///
/// If another backup runs, or if nobody can write the folder.
pub fn quick_snapshot(home: &Path, label: &str) -> Result<QuickSnapshot, StoreError> {
    let _turn = take_turn(home)?;
    let root = home.join(FOLDER);
    let time = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let id = free_name(&root, &format!("{time}-{label}"));
    let staging = root.join(format!(".{id}.{}.partial", process::id()));
    fs::remove_dir_all(&staging).ok();
    let mut folder = DirBuilder::new();
    folder.mode(ONLY_OWNER_FOLDER);
    folder
        .recursive(true)
        .create(&root)
        .map_err(|error| at_file(&root, error))?;
    set_mode(&root, ONLY_OWNER_FOLDER)?;
    folder
        .recursive(false)
        .create(&staging)
        .map_err(|error| at_file(&staging, error))?;
    info!(target: LOG, "quick snapshot phase=copy status=started id={id}");

    let mut copy = Copy {
        home,
        staging: &staging,
        sizes: Vec::new(),
        failed: Vec::new(),
        warnings: Vec::new(),
    };
    for place in PLACES {
        let source = home.join(place);
        if source.is_dir() {
            copy.add_folder(&source)?;
        } else if source.is_file() {
            copy.add(&source, place, "")?;
        }
    }
    let Copy {
        sizes,
        failed,
        mut warnings,
        ..
    } = copy;
    let names = failed.join(", ");
    if !failed.is_empty() {
        warnings.push(format!(
            "  ⚠ CRITICAL: could not snapshot DB file(s): {names}"
        ));
        warnings.push(format!(
            "  ⚠ If sessions disappear after the update, check {}. To restore a newer snapshot, start `hermes` in a \
             terminal and run `/backup snapshot list`, then `/backup snapshot restore <id>` (CLI only).",
            show_path(&root),
        ));
        error!(target: LOG, "Quick snapshot failed to capture DB file(s): {names}");
    }
    if sizes.is_empty() {
        fs::remove_dir_all(&staging).ok();
        if !failed.is_empty() {
            warnings.push(format!(
                "  ⚠ Snapshot aborted: no files captured (failed DBs: {names})"
            ));
        }
        return Ok(QuickSnapshot { id: None, warnings });
    }
    let (count, bytes) = (sizes.len(), sizes.iter().map(|(_, size)| size).sum::<u64>());
    let mut files = JsonObject::default();
    for (place, size) in &sizes {
        files.insert(place, number(*size));
    }
    let failed_files = failed.iter().map(|place| Json::from(place.as_str()));
    let manifest = object([
        ("id", id.as_str().into()),
        ("timestamp", time.as_str().into()),
        ("label", label.into()),
        ("file_count", number(count as u64)),
        ("total_size", number(bytes)),
        ("files", (&files).into()),
        ("failed_dbs", failed_files.collect()),
        ("oversized_skipped", Json::from_iter::<[Json; 0]>([])),
    ]);
    let path = staging.join("manifest.json");
    fs::write(&path, manifest.to_pretty_ascii()).map_err(|error| at_file(&path, error))?;
    publish(&staging, &root.join(&id))?;
    if failed.is_empty() {
        prune(&root);
    } else {
        warn!(
            target: LOG,
            "Skipping snapshot prune because {} DB(s) failed to capture and/or 0 were oversized — preserving older \
             snapshots as recovery source",
            failed.len(),
        );
    }
    info!(target: LOG, "quick snapshot phase=copy status=complete id={id} files={count} bytes={bytes}");
    Ok(QuickSnapshot {
        id: Some(id),
        warnings,
    })
}

fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
    let mut object = JsonObject::default();
    for (name, value) in members {
        object.insert(name, value);
    }
    (&object).into()
}

fn number(number: u64) -> Json {
    serde_json::Value::from(number).into()
}

/// Only one backup of a home runs at a time. The close of the file ends the turn.
fn take_turn(home: &Path) -> Result<File, StoreError> {
    let path = home.join(".backup.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(&path)
        .map_err(|error| at_file(&path, error))?;
    let start = Instant::now();
    while let Err(error) = file.try_lock() {
        let is_late = start.elapsed() >= WAIT_FOR_TURN;
        if is_late || !matches!(error, TryLockError::WouldBlock) {
            return Err(StoreError::Backup(
                "another ferrmes backup is already running".to_owned(),
            ));
        }
        thread::sleep(PAUSE);
    }
    Ok(file)
}

fn free_name(root: &Path, name: &str) -> String {
    let mut number = 2;
    let mut free = name.to_owned();
    while root.join(&free).exists() {
        free = format!("{name}-{number}");
        number += 1;
    }
    free
}

struct Copy<'a> {
    home: &'a Path,
    staging: &'a Path,
    sizes: Vec<(String, u64)>,
    /// The databases without a copy.
    failed: Vec<String>,
    warnings: Vec<String>,
}

impl Copy<'_> {
    /// Copies each file below a folder. As `rglob` of Python, it does not go into a folder behind a link.
    fn add_folder(&mut self, folder: &Path) -> Result<(), StoreError> {
        let mut folders = vec![folder.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(path);
                    continue;
                }
                let Ok(place) = path.strip_prefix(self.home) else {
                    continue;
                };
                // These files are large, and a board works without them.
                let is_large = place
                    .iter()
                    .any(|part| part == "workspaces" || part == "attachments");
                if path.is_file() && !is_large {
                    self.add(&path, &show_path(place).to_string(), " of NULs?")?;
                }
            }
        }
        Ok(())
    }

    /// `zeros` ends the warning about a database that has only zeros.
    fn add(&mut self, source: &Path, place: &str, zeros: &str) -> Result<(), StoreError> {
        let target = self.staging.join(place);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|error| at_file(folder, error))?;
        }
        if source.extension() == Some(OsStr::new("db")) {
            if !BackupAdmin::new(source, false).backup_to(&target, WAIT) {
                self.note_failure(source, place, zeros);
                return Ok(());
            }
        } else if let Err(error) = copy_with_times(source, &target) {
            let error = os_error(&error, &[source]);
            warn!(target: LOG, "Could not snapshot {place}: {error}");
            return Ok(());
        }
        match target.metadata() {
            Ok(metadata) => {
                self.sizes.push((place.to_owned(), metadata.len()));
            }
            Err(error) => {
                let error = os_error(&error, &[&target]);
                warn!(target: LOG, "Could not snapshot {place}: {error}");
            }
        }
        Ok(())
    }

    fn note_failure(&mut self, source: &Path, place: &str, zeros: &str) {
        self.failed.push(place.to_owned());
        self.warnings.push(format!(
            "  ⚠ Snapshot: SQLite safe copy FAILED for {place} — file may be locked or corrupted"
        ));
        if NoDatabase::at(source) == Some(NoDatabase::Empty)
            && let Ok(metadata) = source.metadata()
        {
            self.warnings.push(format!(
                "  ⚠ Snapshot: {place} looks ZEROED (no SQLite header; {} bytes{zeros})",
                metadata.len(),
            ));
        }
    }
}

fn copy_with_times(source: &Path, target: &Path) -> io::Result<()> {
    let metadata = source.metadata()?;
    fs::copy(source, target)?;
    let times = FileTimes::new()
        .set_accessed(metadata.accessed()?)
        .set_modified(metadata.modified()?);
    // The copy has the rights of the file, and the owner of a file without the right to write can still open it so.
    File::open(target)?.set_times(times)
}

/// Closes the copy for other users, writes it to the disk, and only then gives it its name. So a snapshot with a name is
/// complete, also after a crash.
fn publish(staging: &Path, target: &Path) -> Result<(), StoreError> {
    let mut folders = vec![staging.to_owned()];
    let mut files = Vec::new();
    let mut next = 0;
    while next < folders.len() {
        let folder = folders[next].clone();
        next += 1;
        for entry in fs::read_dir(&folder).map_err(|error| at_file(&folder, error))? {
            let path = entry.map_err(|error| at_file(&folder, error))?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    for folder in &folders {
        set_mode(folder, ONLY_OWNER_FOLDER)?;
    }
    for file in &files {
        set_mode(file, ONLY_OWNER)?;
    }
    let saved = files
        .iter()
        .try_for_each(|path| sync(path, |_| false))
        .and_then(|()| {
            // Some disks cannot do this for a folder, and then there is nothing to wait for.
            let is_unknown = |error| matches!(error, Errno::INVAL | Errno::NOTSUP);
            folders.iter().try_for_each(|path| sync(path, is_unknown))
        });
    if let Err(error) = saved {
        fs::remove_dir_all(staging).ok();
        return Err(error);
    }
    fs::rename(staging, target).map_err(|error| at_file(staging, error))?;
    for folder in target.ancestors().skip(1).take(2) {
        sync(folder, |_| true).ok();
    }
    Ok(())
}

fn sync(path: &Path, may_fail: impl Fn(Errno) -> bool) -> Result<(), StoreError> {
    let synced = File::open(path).and_then(|file| match file.sync_all() {
        Err(error) if Errno::from_io_error(&error).is_some_and(may_fail) => Ok(()),
        synced => synced,
    });
    synced.map_err(|error| at_file(path, error))
}

fn set_mode(path: &Path, mode: u32) -> Result<(), StoreError> {
    fs::set_permissions(path, Permissions::from_mode(mode)).map_err(|error| at_file(path, error))
}

fn prune(root: &Path) {
    let is_snapshot = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        path.is_dir() && !name.starts_with('.') && !name.ends_with(".partial")
    };
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    let mut snapshots: Vec<_> = entries
        .map(|entry| entry.path())
        .filter(is_snapshot)
        .collect();
    snapshots.sort_unstable_by(|one, other| other.cmp(one));
    for snapshot in snapshots.iter().skip(KEEP) {
        if let Err(error) = fs::remove_dir_all(snapshot) {
            let name = show_path(snapshot.file_name().unwrap_or_default());
            let error = os_error(&error, &[snapshot]);
            warn!(target: LOG, "Failed to prune snapshot {name}: {error}");
        }
    }
}
