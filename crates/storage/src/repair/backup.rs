//! Copies the damaged files before the repair, and looks for space on the disk.

use std::{
    ffi::OsStr,
    fs::{self, File, FileTimes},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
};

use chrono::Local;
use rustix::fs::statvfs;
use sha2::{Digest, Sha256};
use tracing::{error, info, warn};

use crate::{
    files::{
        beside, folder_of,
        live::{has_connection, with_closed_file},
    },
    hermes_format::{LOG, os_error, os_error_with, show_path},
};

use super::{SIDE_FILES, all_files, remove};

const MOST_BACKUPS: usize = 3;
/// What must stay free on the disk, so that other programs can go on.
const FREE_BYTES: u64 = 256 * 1024 * 1024;
const FREE_PART_OF_DISK: u64 = 50;

/// Returns the path of the backup, or why there is none.
pub(crate) fn save(database: &Path) -> Result<PathBuf, String> {
    save_with_log(database).map_err(|(shown, _)| shown)
}

/// Returns the path of the backup, or `(user_reason, hermes_log_reason)` when refused.
pub(super) fn save_with_log(database: &Path) -> Result<PathBuf, (String, String)> {
    let shown = show_path(database);
    if has_connection(database) {
        let reason = format!(
            "a connection to {shown} is still open in this process; raw-copying it would cancel that connection's POSIX \
             advisory locks. Close all SessionDB handles first."
        );
        error!(target: LOG, "Refusing to raw-copy {shown} for backup: {reason}");
        return Err((reason.clone(), reason));
    }
    let time = Local::now().format("%Y%m%d_%H%M%S");
    let name = format!(".malformed-backup-{time}");
    let mut backup = beside(database, &name);
    let mut number = 0;
    while backup.exists() {
        number += 1;
        backup = beside(database, &format!("{name}_{number}"));
    }
    remove_unfinished(database);
    // A program that starts again and again would copy the same bytes each time.
    if let Some(newest) = backups(database).into_iter().next()
        && let Some(content) = content_hash(database)
        && content_hash(&newest) == Some(content)
    {
        info!(
            target: LOG,
            "Reusing existing forensic backup {} (identical to the damaged DB).",
            show_path(&newest),
        );
        return Ok(newest);
    }
    if let Some((shown_reason, log_reason)) = no_space_for_backup_with_log(database) {
        error!(target: LOG, "Refusing forensic backup of {shown}: {log_reason}");
        return Err((shown_reason, log_reason));
    }
    let unfinished = beside(database, &format!(".backup-staging-{time}"));
    copy_files(database, &unfinished, &backup).map_err(|error| {
        warn!(target: LOG, "Could not back up malformed DB {shown}: {error}");
        let msg = format!("backup copy failed: {error}");
        (msg.clone(), msg)
    })?;
    remove_old(database);
    Ok(backup)
}

/// The backups of the database, the newest first.
fn backups(database: &Path) -> Vec<PathBuf> {
    let mut backups = files_with(database, |rest| {
        rest.starts_with(".malformed-backup-")
            && !SIDE_FILES.iter().any(|suffix| rest.ends_with(suffix))
    });
    backups.sort_unstable();
    backups.reverse();
    backups
}

/// The files in the folder whose name is that of the database with a text behind it that fits.
fn files_with(database: &Path, fits: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Some(name) = database.file_name().and_then(OsStr::to_str) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(folder_of(database)) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let rest = path.file_name().and_then(OsStr::to_str);
            rest.and_then(|rest| rest.strip_prefix(name))
                .is_some_and(&fits)
        })
        .collect()
}

/// Removes what a program left that stopped in the middle of a backup.
fn remove_unfinished(database: &Path) {
    let unfinished = files_with(database, |rest| {
        rest.starts_with(".backup-staging-")
            || rest.starts_with(".malformed-backup-") && rest.contains(".incomplete")
    });
    for path in unfinished {
        remove(&path).ok();
    }
}

fn remove_old(database: &Path) {
    for old in backups(database).iter().skip(MOST_BACKUPS) {
        for path in all_files(old) {
            if let Err(error) = remove(&path) {
                warn!(
                    target: LOG,
                    "Could not prune stale DB backup {}: {}",
                    show_path(&path),
                    os_error(&error, &[&path]),
                );
            }
        }
    }
}

/// A hash of the database and of the files beside it, each with its name and its size.
fn content_hash(database: &Path) -> Option<[u8; 32]> {
    with_closed_file(database, || {
        let mut hash = Sha256::new();
        for (name, path) in ["main"]
            .into_iter()
            .chain(SIDE_FILES)
            .zip(all_files(database))
        {
            if name != "main" && !path.exists() {
                continue;
            }
            let file = File::open(&path)?;
            hash.update(format!("\0{name}:{}\0", file.metadata()?.len()));
            let mut file = BufReader::with_capacity(1024 * 1024, file);
            loop {
                let bytes = file.fill_buf()?;
                if bytes.is_empty() {
                    break;
                }
                hash.update(bytes);
                let length = bytes.len();
                file.consume(length);
            }
        }
        Ok(hash.finalize().into())
    })
}

/// The database gets its name last. So a backup with this name is always complete.
fn copy_files(database: &Path, unfinished: &Path, backup: &Path) -> Result<(), String> {
    let files: Vec<_> = all_files(database)
        .zip(all_files(unfinished))
        .zip(all_files(backup))
        .map(|((from, unfinished), to)| (from, unfinished, to))
        .filter(|(from, ..)| from == database || from.exists())
        .collect();
    let mut finished = Vec::new();
    let mut copy = || {
        for (from, unfinished, _) in &files {
            copy_file(from, unfinished)?;
        }
        for (_, unfinished, to) in files.iter().rev() {
            fs::rename(unfinished, to).map_err(os_error_with(&[unfinished, to]))?;
            finished.push(to);
        }
        Ok(())
    };
    let copied = copy();
    if copied.is_err() {
        let unfinished = files.iter().map(|(_, unfinished, _)| unfinished);
        for path in unfinished.chain(finished) {
            remove(path).ok();
        }
    }
    copied
}

/// Copies the content, the rights and the times. `fs::copy` does not say which of the two files its error is about.
fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    let mut source = File::open(from).map_err(os_error_with(&[from]))?;
    let mut copy = File::create(to).map_err(os_error_with(&[to]))?;
    io::copy(&mut source, &mut copy).map_err(os_error_with(&[from, to]))?;
    let copy_rest = || {
        let metadata = source.metadata()?;
        copy.set_permissions(metadata.permissions())?;
        let times = FileTimes::new()
            .set_accessed(metadata.accessed()?)
            .set_modified(metadata.modified()?);
        copy.set_times(times)
    };
    copy_rest().map_err(os_error_with(&[to]))
}

/// The space that a copy needs, and the space that the disk has.
struct Space {
    /// The size of the database with the files beside it.
    needed: u64,
    free: u64,
    /// What must stay free.
    reserve: u64,
}

impl Space {
    /// An error counts as no space: a full disk is a likely reason for it.
    fn of(database: &Path, purpose: &str) -> Result<Self, String> {
        let folder = folder_of(database);
        let read = || {
            let needed = size(database)?;
            let disk = statvfs(folder).map_err(|error| os_error(&error.into(), &[folder]))?;
            let total = disk.f_blocks * disk.f_frsize;
            Ok(Self::new(needed, total, disk.f_bavail * disk.f_frsize))
        };
        read().map_err(|error: String| {
            format!(
                "could not determine free space on {} ({error}); refusing the {purpose} rather than risk filling the volume",
                show_path(folder),
            )
        })
    }

    fn new(needed: u64, total: u64, free: u64) -> Self {
        Self {
            needed,
            free,
            reserve: FREE_BYTES.max(total / FREE_PART_OF_DISK),
        }
    }

    /// Why there is not enough space for a backup.
    fn problem_of_backup_for(&self, database: &Path, bin: &str) -> Option<String> {
        (self.free < self.needed + self.reserve).then(|| {
            format!(
                "only {}GB free on {}; copying the damaged DB needs {}GB and must leave {}GB headroom. {}",
                gigabytes(self.free),
                show_path(folder_of(database)),
                gigabytes(self.needed),
                gigabytes(self.reserve),
                hint_for(database, bin),
            )
        })
    }

    #[cfg(test)]
    fn problem_of_backup(&self, database: &Path) -> Option<String> {
        self.problem_of_backup_for(database, "ferrmes")
    }

    /// The repair needs one copy, and `SQLite` can need two more while it writes the copy again.
    fn problem_of_repair(&self, database: &Path) -> Option<String> {
        (self.free < 3 * self.needed + self.reserve).then(|| {
            format!(
                "only {}GB free on {}; the repair snapshot needs up to {}GB, VACUUM may need another {}GB, and {}GB must \
                 remain as headroom. Free disk space, then retry.",
                gigabytes(self.free),
                show_path(folder_of(database)),
                gigabytes(self.needed),
                gigabytes(2 * self.needed),
                gigabytes(self.reserve),
            )
        })
    }
}

/// The size of the database with the files beside it.
fn size(database: &Path) -> Result<u64, String> {
    let mut size = 0;
    for path in all_files(database) {
        if path == database || path.exists() {
            size += path.metadata().map_err(os_error_with(&[&path]))?.len();
        }
    }
    Ok(size)
}

fn hint_for(database: &Path, bin: &str) -> String {
    format!(
        "Free disk space, then retry (or recover manually with `{bin} sessions recover --source {} --inspect-only` \
         first).",
        show_path(database)
    )
}

fn no_space_for_backup_with_log(database: &Path) -> Option<(String, String)> {
    match Space::of(database, "forensic copy") {
        Ok(space) => {
            let shown = space.problem_of_backup_for(database, "ferrmes")?;
            let log = space.problem_of_backup_for(database, "hermes")?;
            Some((shown, log))
        }
        Err(reason) => Some((
            format!("{reason}. {}", hint_for(database, "ferrmes")),
            format!("{reason}. {}", hint_for(database, "hermes")),
        )),
    }
}

#[cfg(test)]
fn no_space_for_backup(database: &Path) -> Option<String> {
    no_space_for_backup_with_log(database).map(|(shown, _)| shown)
}

pub(super) fn no_space_for_repair(database: &Path) -> Option<String> {
    match Space::of(database, "repair snapshot") {
        Ok(space) => space.problem_of_repair(database),
        Err(reason) => Some(reason),
    }
}

/// The problems of a backup and of a repair on a disk of another size.
#[cfg(test)]
pub(crate) fn space_problems(database: &Path, total: u64, free: u64) -> [Option<String>; 2] {
    let space = Space::new(size(database).unwrap(), total, free);
    [
        space.problem_of_backup(database),
        space.problem_of_repair(database),
    ]
}

fn gigabytes(bytes: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "the text has only two decimals")]
    let gigabytes = bytes as f64 / 1e9;
    format!("{gigabytes:.2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_that_stops_at_its_end_leaves_nothing() {
        let home = tempfile::tempdir().unwrap();
        let [database, unfinished, backup] =
            ["state.db", "unfinished", "backup"].map(|name| home.path().join(name));
        fs::write(&database, "content").unwrap();
        fs::write(beside(&database, "-wal"), "log").unwrap();
        // The last step cannot give the database this name. The log has its new name then already.
        fs::create_dir(&backup).unwrap();
        let error = copy_files(&database, &unfinished, &backup).unwrap_err();
        assert_eq!(
            error,
            format!(
                "[Errno 21] Is a directory: '{}' -> '{}'",
                unfinished.display(),
                backup.display()
            )
        );
        let names = fs::read_dir(home.path()).unwrap();
        let mut names: Vec<_> = names.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["backup", "state.db", "state.db-wal"]);
    }

    #[test]
    fn a_part_of_the_complete_disk_stays_free() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        fs::write(&path, "123").unwrap();
        let output = std::process::Command::new("df")
            .arg("-Pk")
            .arg(home.path())
            .output()
            .unwrap();
        let output = String::from_utf8(output.stdout).unwrap();
        let blocks = output.lines().last().unwrap().split_whitespace().nth(1);
        let total = blocks.unwrap().parse::<u64>().unwrap() * 1024;
        let space = Space::of(&path, "copy").unwrap();
        assert_eq!(space.needed, 3);
        assert!(space.free <= total);
        assert_eq!(space.reserve, FREE_BYTES.max(total / 50));
    }

    #[test]
    fn a_disk_that_nobody_can_ask_has_no_space() {
        let home = tempfile::tempdir().unwrap();
        let database = home.path().join("state.db");
        let reason = format!(
            "could not determine free space on {} ([Errno 2] No such file or directory: '{}'); refusing the repair \
             snapshot rather than risk filling the volume",
            home.path().display(),
            database.display()
        );
        assert_eq!(no_space_for_repair(&database), Some(reason));
        assert!(
            no_space_for_backup(&database).is_some_and(|reason| reason.contains("forensic copy"))
        );
    }

    #[test]
    fn no_space_for_backup_shows_ferrmes_and_logs_hermes_keeping_ferrmes_in_path() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("ferrmes-profile");
        fs::create_dir_all(&folder).unwrap();
        let database = folder.join("state.db");
        let space = Space::new(100_000_000, 1_000_000_000, 10_000_000);
        let shown = space.problem_of_backup_for(&database, "ferrmes").unwrap();
        let log = space.problem_of_backup_for(&database, "hermes").unwrap();
        let expected_shown = format!(
            "only 0.01GB free on {}; copying the damaged DB needs 0.10GB and must leave 0.27GB headroom. \
             Free disk space, then retry (or recover manually with `ferrmes sessions recover --source {} --inspect-only` first).",
            folder.display(),
            database.display(),
        );
        let expected_log = format!(
            "only 0.01GB free on {}; copying the damaged DB needs 0.10GB and must leave 0.27GB headroom. \
             Free disk space, then retry (or recover manually with `hermes sessions recover --source {} --inspect-only` first).",
            folder.display(),
            database.display(),
        );
        assert_eq!(shown, expected_shown);
        assert_eq!(log, expected_log);
    }
}
