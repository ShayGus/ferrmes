//! How long the gateway started no jobs: `cron/dispatch_hold.py`. A job that runs once must not be lost in this time.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_access::access::ask::{Done, ask};
use ferrmes_base::{files, python, rules::live::Live};
use serde_json::{Value, json};

use super::{files::read_text, store::Paths};

const FILE: &str = "dispatch_held.json";
const TICK_SLACK: f64 = 60.0;
const MOST_EXTRA: f64 = 1800.0;

/// Since when each store waits.
static SINCE: LazyLock<Mutex<HashMap<PathBuf, f64>>> = LazyLock::new(Mutex::default);

/// The time of the wait: its start and the last time that somebody saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub since: f64,
    pub last: f64,
}

/// `read(folder)`.
pub fn read(folder: &Path) -> Option<Held> {
    let text = read_text(&folder.join(FILE)).ok()?;
    let value: Value = python::parse(&text).ok()?;
    Some(Held {
        since: python::number(value.get("since")?)?,
        last: python::number(value.get("last")?)?,
    })
}

/// `note_held()`.
pub async fn note(near: &Live<'_>) -> Done<()> {
    let folder = Paths::now(near).await?.folder;
    let now: f64 = ask(near, "time:time", json!([])).await?;
    let mut all = SINCE.lock().unwrap_or_else(PoisonError::into_inner);
    let since = *all
        .entry(folder.clone())
        .or_insert_with(|| match read(&folder) {
            Some(held) if now - held.last <= 2.0 * TICK_SLACK => held.since,
            _ => now,
        });
    drop(all);
    // The next minute writes it again.
    files::write_json(&folder.join(FILE), &json!({"since": since, "last": now})).ok();
    Ok(())
}

/// `note_dispatching()`.
pub async fn end(near: &Live<'_>) -> Done<()> {
    let folder = Paths::now(near).await?.folder;
    let mut all = SINCE.lock().unwrap_or_else(PoisonError::into_inner);
    all.remove(&folder);
    Ok(())
}

/// `grace_starts_at(folder, due_at, grace)`.
pub fn grace_start(folder: &Path, due: f64, grace: f64) -> f64 {
    match read(folder) {
        Some(held)
            if held.since - grace <= due
                && due <= held.last + TICK_SLACK
                && due >= held.last - MOST_EXTRA =>
        {
            due.max(held.last + TICK_SLACK)
        }
        _ => due,
    }
}
