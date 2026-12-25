//! The triggers of the indexes for a change of a message.

use rusqlite::Connection;
use tracing::info;

use crate::hermes_format::LOG;

use super::form::Form;

const UPDATE_TRIGGERS: [&str; 2] = ["messages_fts_update", "messages_fts_trigram_update"];

/// An older Hermes made triggers that run at each change of a message, also if its text stays. In a large file they write
/// so much that they stop other programs. The indexes themselves are right.
pub(super) fn narrow(conn: &Connection) -> rusqlite::Result<()> {
    let broad = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'trigger' AND name IN (?, ?)")?
        .query_map(UPDATE_TRIGGERS, |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .filter(|trigger| !matches!(trigger, Ok((_, sql)) if !is_broad(sql)))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if broad.is_empty() {
        return Ok(());
    }
    for (name, _) in &broad {
        conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {name}"))?;
    }
    Form::of(conn)?.make(conn)?;
    info!(
        target: LOG,
        "Migrated {} broad FTS UPDATE trigger(s) to AFTER UPDATE OF (no rebuild required)",
        broad.len(),
    );
    Ok(())
}

fn is_broad(sql: &str) -> bool {
    let words = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = words.to_uppercase();
    !words.contains("AFTER UPDATE OF ") && words.contains("AFTER UPDATE ON ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_trigger_for_each_change_is_broad() {
        for (sql, expected) in [
            ("CREATE TRIGGER t AFTER UPDATE ON messages BEGIN", true),
            ("create trigger t after\n    update on messages begin", true),
            (
                "CREATE TRIGGER t AFTER UPDATE OF content ON messages BEGIN",
                false,
            ),
            ("CREATE TRIGGER t BEFORE UPDATE ON messages BEGIN", false),
        ] {
            assert_eq!(is_broad(sql), expected, "{sql}");
        }
    }
}
