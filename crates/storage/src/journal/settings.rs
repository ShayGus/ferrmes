//! The settings for the size and the safety of the database.

use ferrmes_yaml::Yaml;
use rusqlite::Connection;
use tracing::warn;

use crate::{
    DatabaseSettings,
    error::if_it_works,
    hermes_format::{LOG, is_whitespace, parse_integer},
    options::to_integer,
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
        if let Some(number) = to_integer(value) {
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
    value: &Yaml,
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
fn level(value: &Yaml) -> Option<usize> {
    let number = match value {
        Yaml::Bool(false) => return Some(0),
        Yaml::Text(text) => {
            let name = text.trim_matches(is_whitespace).to_uppercase();
            if let Some(level) = LEVELS.iter().position(|level| *level == name) {
                return Some(level);
            }
            parse_integer(text)?
        }
        Yaml::Integer(digits) => digits.clone(),
        _ => return None,
    };
    number.parse().ok().filter(|level| *level < LEVELS.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synchronous_from_yaml_changes_only_for_accepted_levels() -> rusqlite::Result<()> {
        let conn = Connection::open_in_memory()?;
        for (expected, values) in [
            (Some(0), &["0", "'OFF'", "off", "false"][..]),
            (Some(1), &["1", "NORMAL"][..]),
            (
                Some(2),
                &["2", "'2'", "' 2 '", "FULL", "full", "Full", "'  FULL  '"][..],
            ),
            (Some(3), &["3", "EXTRA"][..]),
            (
                None,
                &[
                    "-1", "4", "'4'", "2.5", "'2.0'", "PARANOID", "''", "'   '", "[]", "{}",
                    "null", "true", "on",
                ][..],
            ),
        ] {
            for value in values {
                let yaml = format!("database: {{synchronous: {value}}}");
                let settings = DatabaseSettings::from_config(&yaml, |text| text);
                assert_eq!(
                    settings.synchronous.as_ref().and_then(level),
                    expected,
                    "{value}"
                );
                conn.execute_batch("PRAGMA synchronous=0")?;
                apply_settings(&conn, "state.db", &settings)?;
                let actual: usize =
                    conn.pragma_query_value(None, "synchronous", |row| row.get(0))?;
                let applied = expected.filter(|level| !cfg!(target_os = "macos") || *level >= 2);
                assert_eq!(actual, applied.unwrap_or(0), "{value}");
            }
        }
        let settings =
            DatabaseSettings::from_config("database: {wal_autocheckpoint: 1000}", |text| text);
        conn.execute_batch("PRAGMA synchronous=0")?;
        apply_settings(&conn, "state.db", &settings)?;
        assert_eq!(
            conn.pragma_query_value(None, "synchronous", |row| row.get::<_, usize>(0))?,
            0
        );
        Ok(())
    }
}
