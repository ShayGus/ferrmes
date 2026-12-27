//! Adds the tables and columns that a newer Hermes has.
//!
//! Each open that writes does the same, but a profile without a gateway can have none. The work happens on a copy, so an
//! error leaves the file as it was. The rules and the texts are those of `_reconcile.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use tracing::warn;

use crate::{
    StoreError, StoreOptions,
    error::sqlite_message,
    files::{beside, folder_of, live::LiveConnection},
    maintenance::Maintenance,
    schema,
};

use super::{
    BUSY_TIMEOUT, Health, Report, WAIT_FOR_REPAIR, backup, check, connect, connect_alone, copy,
    is_in_use, lock, remove_database,
};

/// The first table or column that is missing, as `SQLite` says it.
pub(crate) fn missing_part(path: &Path) -> Result<Option<String>, StoreError> {
    let conn = LiveConnection::read_only(path)?;
    match schema::columns::check(&conn, folder_of(path)) {
        Err(StoreError::MissingParts(reason)) => Ok(Some(reason)),
        checked => checked.map(|()| None),
    }
}

pub(crate) fn add_missing_parts(path: &Path, options: &StoreOptions, with_backup: bool) -> Report {
    let mut report = Report::default();
    match reconcile(path, options, with_backup, &mut report.backup) {
        Ok(strategy) => report.strategy = Some(strategy),
        Err(reason) => report.error = Some(reason),
    }
    report
}

fn reconcile(
    path: &Path,
    options: &StoreOptions,
    with_backup: bool,
    backup: &mut Option<PathBuf>,
) -> Result<&'static str, String> {
    let _maintenance = Maintenance::reserve(&[folder_of(path)]).map_err(text)?;
    let Some(_lock) = lock(path, WAIT_FOR_REPAIR) else {
        return Err("could not obtain the state.db repair lock".to_owned());
    };
    if is_in_use(path, options) {
        return Err("a live writer still holds state.db; stop it and retry".to_owned());
    }
    let conn = LiveConnection::read_only(path).map_err(text)?;
    need_history(&conn)?;
    drop(conn);
    if missing_part(path).map_err(text)?.is_none() {
        return Ok("already_healthy");
    }
    match check(path) {
        Health::Works => {}
        Health::Damaged { reason, .. } | Health::Unknown(reason) => return Err(reason),
    }
    if with_backup {
        let saved =
            backup::save(path).map_err(|reason| format!("pre-repair backup refused: {reason}"))?;
        *backup = Some(saved);
    }
    let mut guard = connect_alone(path, "BEGIN EXCLUSIVE").map_err(|error| {
        let error = sqlite_message(&error);
        format!("could not acquire exclusive state.db repair ownership: {error}")
    })?;
    let scratch = beside(path, ".reconcile-scratch");
    if let Some(reason) = backup::no_space_for_repair(path) {
        return Err(reason);
    }
    remove_database(&scratch)?;
    let added = add_in_copy(path, &scratch, &mut guard);
    if let Err(failures) = remove_database(&scratch) {
        warn!(target: "hermes_state_reconcile", "Could not remove reconciliation snapshot: {failures}");
    }
    added.map(|()| "reconcile_declarative_schema")
}

fn add_in_copy(path: &Path, scratch: &Path, guard: &mut LiveConnection) -> Result<(), String> {
    let mut conn = connect(scratch, BUSY_TIMEOUT).map_err(text)?;
    copy::copy(path, guard, &mut conn).map_err(|error| error.to_string())?;
    need_history(&conn)?;
    let tx = conn.transaction().map_err(text)?;
    schema::add_declared(&tx, folder_of(path)).map_err(text)?;
    tx.commit().map_err(text)?;
    drop(conn);
    if let Some(reason) = missing_part(scratch).map_err(text)? {
        return Err(format!("schema reconciliation incomplete: {reason}"));
    }
    if let Health::Damaged { reason, .. } | Health::Unknown(reason) = check(scratch) {
        return Err(format!("reconciled snapshot is unhealthy: {reason}"));
    }
    let from = connect(scratch, BUSY_TIMEOUT).map_err(text)?;
    copy::copy(scratch, &from, guard).map_err(|error| error.to_string())
}

/// New empty tables would hide that the chats are lost.
fn need_history(conn: &Connection) -> Result<(), String> {
    let count: i64 = conn
        .query_one(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('sessions', 'messages')",
            [],
            |row| row.get(0),
        )
        .map_err(text)?;
    if count < 2 {
        return Err(
            "canonical history tables are missing; use sessions recover, not additive reconciliation"
                .to_owned(),
        );
    }
    Ok(())
}

fn text(error: impl Into<StoreError>) -> String {
    error.into().to_string()
}
