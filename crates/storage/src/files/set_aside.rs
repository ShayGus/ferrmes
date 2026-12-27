//! Moves a file that is no database away, so that a new one can take its place.

use std::{
    fs,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

use chrono::Local;
use tracing::{error, info, warn};

use crate::StoreError;
use crate::hermes_format::{LOG, os_error, show_path};

use super::{
    LOG as WRITE_AHEAD_LOG, SHARED_MEMORY, beside,
    header::NoDatabase,
    lock_file::{FileLock, try_for},
};

const WAIT: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(20);

/// Keeps other programs from the first steps of an open. Without the lock, the open goes on after some time.
pub(crate) fn lock_first_open(path: &Path) -> Result<Option<FileLock>, StoreError> {
    let lock = lock(path)?;
    if lock.is_none() {
        warn!(
            target: LOG,
            "startup quarantine lock for {} not acquired within 5s; proceeding",
            show_path(path),
        );
    }
    Ok(lock)
}

fn lock(path: &Path) -> Result<Option<FileLock>, StoreError> {
    let path = beside(path, ".quarantine.lock");
    try_for(&path, WAIT, PAUSE).map_err(|source| StoreError::File { path, source })
}

/// Moves the file and the two files beside it. Returns the new path, or nothing if the file is still there or if another
/// program did the work.
///
/// Two programs that start at the same time must not both do this: the second would move the new file of the first.
pub(crate) fn set_aside(
    path: &Path,
    held: Option<&FileLock>,
) -> Result<Option<PathBuf>, StoreError> {
    if held.is_some() {
        return Ok(move_away(path));
    }
    if let Some(_lock) = lock(path)? {
        return Ok(move_away(path));
    }
    error!(
        target: LOG,
        "quarantine lock for {} not acquired within 5s — refusing to quarantine without the cross-process lock. The \
         invalid file is left in place. If sessions fail to load, run `hermes sessions recover --source <state.db> \
         --inspect-only`, or restore a snapshot with `/snapshot list` / `/snapshot restore <id>` (terminal `hermes` \
         chat only).",
        show_path(path),
    );
    Ok(None)
}

fn move_away(path: &Path) -> Option<PathBuf> {
    let shown = show_path(path);
    if !path.exists() {
        info!(target: LOG, "quarantine_invalid_state_db: {shown} already moved by another process");
        return None;
    }
    let kind = match NoDatabase::at(path) {
        Some(NoDatabase::Empty) => "zeroed",
        Some(NoDatabase::Other) => "notadb",
        None => {
            info!(
                target: LOG,
                "quarantine_invalid_state_db: {shown} is no longer invalid (another process quarantined it and a fresh \
                 DB was created)",
            );
            return None;
        }
    };
    let time = Local::now().format("%Y%m%d-%H%M%S");
    let name = format!(".{kind}-{time}-{}", process::id());
    let mut new_path = beside(path, &format!("{name}.bak"));
    let mut number = 0;
    while new_path.exists() {
        number += 1;
        new_path = beside(path, &format!("{name}-{number}.bak"));
    }
    if let Err(error) = fs::rename(path, &new_path) {
        let error = os_error(&error, &[path, &new_path]);
        error!(target: LOG, "Failed to quarantine invalid {shown}: {error}");
        return None;
    }
    for suffix in [WRITE_AHEAD_LOG, SHARED_MEMORY] {
        // The database is safe already, and these two can be missing.
        let side = beside(path, suffix);
        if side.exists() {
            fs::rename(side, beside(&new_path, suffix)).ok();
        }
    }
    Some(new_path)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn quarantine_leaves_dangling_links_in_place() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        fs::write(&path, "invalid").unwrap();
        let sides = [WRITE_AHEAD_LOG, SHARED_MEMORY].map(|suffix| beside(&path, suffix));
        for side in &sides {
            symlink("missing", side).unwrap();
        }
        assert!(move_away(&path).is_some());
        assert!(sides.iter().all(|side| side.is_symlink()));
    }

    #[test]
    fn a_lock_error_names_the_lock_file() {
        let home = tempfile::tempdir().unwrap();
        // A store uses the folder behind a link.
        let path = home.path().canonicalize().unwrap().join("state.db");
        let lock = beside(&path, ".quarantine.lock");
        fs::create_dir(&lock).unwrap();
        let error = crate::Store::open(&path, crate::StoreOptions::default()).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("[Errno 21] Is a directory: '{}'", lock.display())
        );
    }
}
