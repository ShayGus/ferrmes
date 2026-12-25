//! The settings for the size and the safety of the database.

use rusqlite::Connection;
use tracing::warn;

use crate::{
    DatabaseSettings,
    error::if_it_works,
    hermes_format::{LOG, is_whitespace, parse_integer},
    options::Setting,
};

/// The levels of `PRAGMA synchronous`, from the lowest.
const LEVELS: [&str; 4] = ["OFF", "NORMAL", "FULL", "EXTRA"];

/// Gives a connection the settings that the owner chose. A wrong one does not stop the open.
pub(crate) fn apply_settings(
    conn: &Connection,
    label: &str,
    settings: &DatabaseSettings,
) -> rusqlite::Result<()> {
    for (name, value) in &settings.sizes {
        if let Some(number) = value.to_integer() {
            set(conn, name, &number)?;
        } else {
            warn!(target: LOG, "{label}: ignoring non-integer database.{name}={value}");
        }
    }
    match &settings.synchronous {
        Some(value) => set_synchronous(conn, label, value, cfg!(target_os = "macos")),
        None => Ok(()),
    }
}

pub(crate) fn set_synchronous(
    conn: &Connection,
    label: &str,
    value: &Setting,
    is_macos: bool,
) -> rusqlite::Result<()> {
    let Some(level) = level(value) else {
        warn!(
            target: LOG,
            "{label}: ignoring unrecognized database.synchronous={value} (expected OFF, NORMAL, FULL, EXTRA, or 0-3)",
        );
        return Ok(());
    };
    if is_macos && level < 2 {
        warn!(
            target: LOG,
            "{label}: refusing database.synchronous={} on macOS; keeping FULL. Darwin's fsync() does not guarantee \
             write ordering, so a lower level readmits the half-written btree pages FULL exists to prevent.",
            LEVELS[level],
        );
        return Ok(());
    }
    set(conn, "synchronous", &level.to_string())
}

/// Hermes goes on without a setting that `SQLite` refuses.
fn set(conn: &Connection, name: &str, value: &str) -> rusqlite::Result<()> {
    if_it_works(conn.execute_batch(&format!("PRAGMA {name}={value}")))?;
    Ok(())
}

/// In YAML, a plain `off` is the same as `false`. A plain `on` says no level.
fn level(value: &Setting) -> Option<usize> {
    let number = match value {
        Setting::Bool(false) => return Some(0),
        Setting::Text(text) => {
            let name = text.trim_matches(is_whitespace).to_uppercase();
            if let Some(level) = LEVELS.iter().position(|level| *level == name) {
                return Some(level);
            }
            parse_integer(text)?
        }
        Setting::Integer(digits) => digits.clone(),
        _ => return None,
    };
    number.parse().ok().filter(|level| *level < LEVELS.len())
}
