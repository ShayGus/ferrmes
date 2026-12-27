//! Restore checked pages without replacing a file that `SQLite` still uses.
//! Restore protocol and diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{fs, io, path::Path, thread, time::Duration};

use rusqlite::{
    Connection, OptionalExtension,
    backup::{Backup, StepResult},
    types::ValueRef,
};

use crate::{
    StoreError,
    files::{
        beside, folder_of,
        live::{LiveConnection, has_connection, try_with_closed_file},
        resolved,
    },
    holders::foreign_holders,
};

use super::{DEFAULT_MAX_BYTES, WAIT, copy::safe_copy, maintenance::Maintenance, verify::verify};

pub(super) const RESTORE_LOG: &str = "hermes_cli.backup_restore";
const WAIT_STEP: Duration = Duration::from_millis(250);

pub(super) fn epoch_floor(dst: &Path) -> Result<i64, StoreError> {
    epoch(dst).map_err(|source| StoreError::RestoreEpoch {
        path: dst.to_owned(),
        source: Box::new(source),
    })
}

fn epoch(path: &Path) -> Result<i64, StoreError> {
    if !path.exists() {
        return Ok(0);
    }
    let conn = LiveConnection::read_only(path)?;
    if !has_table(&conn, "runtime_epoch")? {
        return Ok(0);
    }
    let value = conn
        .query_row(
            "SELECT epoch FROM runtime_epoch WHERE singleton=1",
            [],
            |row| {
                Ok(match row.get_ref(0)? {
                    ValueRef::Integer(epoch) => Some(epoch),
                    ValueRef::Text(text) | ValueRef::Blob(text) => std::str::from_utf8(text)
                        .ok()
                        .and_then(|s| s.trim().parse().ok()),
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "Hermes uses int() on values from SQLite"
                    )]
                    ValueRef::Real(number)
                        if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
                            .contains(&number) =>
                    {
                        Some(number as i64)
                    }
                    _ => None,
                })
            },
        )
        .optional()?;
    value
        .unwrap_or(Some(0))
        .ok_or_else(|| StoreError::InvalidNumber("runtime epoch".into()))
}

pub(super) fn has_table(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    conn.query_row("SELECT 1 FROM sqlite_master WHERE name=?", [name], |_| {
        Ok(())
    })
    .optional()
    .map(|row| row.is_some())
}

pub(super) fn restore(
    src: &Path,
    dst: &Path,
    before_publish: Option<&mut dyn FnMut() -> io::Result<()>>,
) -> bool {
    let source_check = verify(src, DEFAULT_MAX_BYTES, true);
    if source_check.valid != Some(true) {
        tracing::error!(target: RESTORE_LOG, "Refusing SQLite restore from {}: {}", src.display(), source_check.message);
        return false;
    }
    match reserved_restore(src, dst, before_publish) {
        Ok(restored) => restored,
        Err(error) => {
            tracing::error!(target: RESTORE_LOG, "{error}");
            false
        }
    }
}

fn reserved_restore(
    src: &Path,
    dst: &Path,
    before_publish: Option<&mut dyn FnMut() -> io::Result<()>>,
) -> Result<bool, StoreError> {
    let target = resolved(dst);
    let _maintenance =
        Maintenance::reserve([folder_of(dst), folder_of(&target)]).map_err(|source| {
            StoreError::File {
                path: dst.to_owned(),
                source,
            }
        })?;
    let canonical = dst.file_name().is_some_and(|n| n == "state.db")
        || target.file_name().is_some_and(|n| n == "state.db");
    let floor = if canonical {
        let destination = epoch_floor(dst)?;
        (destination > epoch(src)?).then_some(destination)
    } else {
        None
    };
    if let Some(floor) = floor {
        let staged = tempfile::Builder::new()
            .prefix(".restore-epoch-")
            .tempdir_in(folder_of(dst))
            .map_err(|source| StoreError::File {
                path: dst.to_owned(),
                source,
            })?;
        let image = staged.path().join("state.db");
        if !safe_copy(src, &image, WAIT) {
            return Err(StoreError::NotWritable(
                "Unable to stage a restore with a safe runtime epoch".into(),
            ));
        }
        {
            let conn = LiveConnection::open(&image)?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS runtime_epoch (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                epoch INTEGER NOT NULL CHECK (epoch > 0), instance_id TEXT NOT NULL)",
            )?;
            conn.execute(
                "INSERT INTO runtime_epoch VALUES(1,?, 'offline-restore')
                ON CONFLICT(singleton) DO UPDATE SET epoch=excluded.epoch,
                instance_id=excluded.instance_id",
                [floor],
            )?;
        }
        fs::set_permissions(&image, file_mode(src)?).map_err(|source| StoreError::File {
            path: image.clone(),
            source,
        })?;
        Ok(restore_pages(&image, dst, before_publish))
    } else {
        Ok(restore_pages(src, dst, before_publish))
    }
}

fn file_mode(path: &Path) -> Result<fs::Permissions, StoreError> {
    fs::metadata(path)
        .map(|meta| meta.permissions())
        .map_err(|source| StoreError::File {
            path: path.to_owned(),
            source,
        })
}

fn restore_pages(
    src: &Path,
    dst: &Path,
    mut before_publish: Option<&mut dyn FnMut() -> io::Result<()>>,
) -> bool {
    let mut callback_ran = false;
    match publish_pages(src, dst, &mut before_publish, &mut callback_ran) {
        Ok(true) => {
            let mode = file_mode(src).and_then(|mode| {
                fs::set_permissions(dst, mode).map_err(|source| StoreError::File {
                    path: dst.to_owned(),
                    source,
                })
            });
            if let Err(error) = mode {
                tracing::warn!(target: RESTORE_LOG, "Restored {} but could not apply the snapshot's file mode: {error}", dst.display());
            }
            true
        }
        Ok(false) => false,
        Err(error) => {
            tracing::warn!(target: RESTORE_LOG, "SQLite safe restore failed for {} -> {}: {error}", src.display(), dst.display());
            if callback_ran {
                return false;
            }
            match replace_file(src, dst, before_publish) {
                Ok(replaced) => replaced,
                Err(error) => {
                    tracing::error!(target: RESTORE_LOG, "Fallback restore also failed for {} -> {}: {error}", src.display(), dst.display());
                    false
                }
            }
        }
    }
}

fn publish_pages(
    src: &Path,
    dst: &Path,
    before_publish: &mut Option<&mut dyn FnMut() -> io::Result<()>>,
    called: &mut bool,
) -> Result<bool, StoreError> {
    let mut target = LiveConnection::open(dst)?;
    if before_publish.is_none()
        && let Err(error) = target.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
    {
        tracing::debug!(target: RESTORE_LOG, "Pre-restore WAL checkpoint of {} skipped: {error}", dst.display());
    }
    let source = LiveConnection::read_only(src)?;
    if before_publish.is_some()
        && source.pragma_query_value(None, "page_count", |row| row.get::<_, u64>(0))? < 2
    {
        tracing::error!(target: RESTORE_LOG, "Restore of {} stopped before publication: the snapshot holds no table; refusing to publish it", dst.display());
        return Ok(false);
    }
    let backup = Backup::new(&source, &mut target)?;
    // After the first step SQLite keeps its destination write transaction open until the final step commits.
    let mut pages = if before_publish.is_some() { 1 } else { -1 };
    loop {
        match backup.step(pages)? {
            StepResult::Done => return Ok(true),
            StepResult::More => {
                if let Some(callback) = before_publish.take() {
                    *called = true;
                    if let Err(error) = callback() {
                        tracing::error!(target: RESTORE_LOG, "Restore of {} stopped before publication: {error}", dst.display());
                        return Ok(false);
                    }
                }
                pages = 1;
            }
            StepResult::Busy | StepResult::Locked => thread::sleep(WAIT_STEP),
            _ => return Ok(false),
        }
    }
}

fn replace_file(
    src: &Path,
    dst: &Path,
    before_publish: Option<&mut dyn FnMut() -> io::Result<()>>,
) -> Result<bool, StoreError> {
    let target = resolved(dst);
    let holders = foreign_holders(&target, None);
    if !holders.is_empty() || has_connection(&target) {
        tracing::error!(target: RESTORE_LOG, "Refusing unlink+move restore of {}: other processes hold the database or its WAL open, or the holder scan could not rule them out ({holders:?}). Stop them and retry.", dst.display());
        return Ok(false);
    }
    let file_error = |source| StoreError::File {
        path: target.clone(),
        source,
    };
    let tmp = tempfile::Builder::new()
        .prefix(".snap_restore-")
        .tempdir_in(folder_of(&target))
        .map_err(file_error)?;
    let image = tmp.path().join("image.db");
    if !safe_copy(src, &image, WAIT) {
        return Ok(false);
    }
    let staged = verify(&image, DEFAULT_MAX_BYTES, true);
    if staged.valid != Some(true) {
        tracing::error!(target: RESTORE_LOG, "Refusing unlink+move restore of {}: the staged copy did not verify ({})", dst.display(), staged.message);
        return Ok(false);
    }
    fs::set_permissions(&image, file_mode(src)?).map_err(file_error)?;
    if let Some(callback) = before_publish
        && let Err(error) = callback()
    {
        tracing::error!(target: RESTORE_LOG, "Restore of {} stopped before publication: {error}", dst.display());
        return Ok(false);
    }
    // Recheck after staging and the callback; keep new tracked connections out through publication.
    try_with_closed_file(&target, || {
        if !foreign_holders(&target, None).is_empty() {
            return Ok(false);
        }
        for suffix in ["-wal", "-shm", "-journal"] {
            match fs::remove_file(beside(&target, suffix)) {
                Ok(()) => (),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(error),
            }
        }
        fs::rename(&image, &target)?;
        Ok(true)
    })
    .unwrap_or(Ok(false))
    .map_err(file_error)
}
