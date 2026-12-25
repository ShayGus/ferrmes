//! The forms that the indexes had in the versions of Hermes.

use rusqlite::Connection;

use crate::{error::is_operational, schema::meta};

use super::{HIGH_WATER, OLD_HIGH_WATER, PROGRESS, SUBSTRINGS, SearchIndex, WORDS, stored_sql};

const CURRENT_WORDS: &str = include_str!("word_index.sql");
const CURRENT_SUBSTRINGS: &str = include_str!("substring_index.sql");
const OLD_WORDS: &str = include_str!("old_word_index.sql");
const OLD_SUBSTRINGS: &str = include_str!("old_substring_index.sql");

/// In `state_meta`: the version of the indexes, and the version that Hermes v1.0.8 makes.
const VERSION_KEY: &str = "fts_storage_version";
const VERSION: &str = "3";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// The indexes read the messages from the table.
    Current,
    /// The indexes have their own copy of each message. The change to the current form takes long, so the user of Hermes
    /// starts it, and until then the old form stays.
    Old,
}

impl Form {
    pub(super) fn of(conn: &Connection) -> rusqlite::Result<Self> {
        let sql = stored_sql(conn, WORDS)?;
        Ok(match sql {
            Some(sql) if !sql.contains("tool_name") => Self::Old,
            _ => Self::Current,
        })
    }

    pub(super) fn words(self) -> &'static str {
        match self {
            Self::Current => CURRENT_WORDS,
            Self::Old => OLD_WORDS,
        }
    }

    pub(super) fn substrings(self) -> &'static str {
        match self {
            Self::Current => CURRENT_SUBSTRINGS,
            Self::Old => OLD_SUBSTRINGS,
        }
    }

    /// Fills one index with all messages.
    pub(super) fn fill(self, index: &str) -> String {
        match self {
            Self::Current => format!("INSERT INTO {index}({index}) VALUES('rebuild');"),
            Self::Old => format!(
                "DELETE FROM {index};
                 INSERT INTO {index}(rowid, content)
                 SELECT id, COALESCE(content, '') || ' ' || COALESCE(tool_name, '') || ' ' || COALESCE(tool_calls, '')
                 FROM messages;"
            ),
        }
    }

    /// Fills both indexes. All messages are in them then, so the notes about a fill that did not end go away.
    pub(super) fn fill_again(self) -> String {
        let mut script = self.fill(WORDS) + &self.fill(SUBSTRINGS);
        if self == Self::Current {
            script += &delete_notes(&[HIGH_WATER, PROGRESS]);
        }
        script
    }
}

pub(super) fn delete_notes(keys: &[&str]) -> String {
    format!(
        "DELETE FROM state_meta WHERE key IN ('{}');",
        keys.join("', '")
    )
}

impl SearchIndex {
    /// Writes the version of the indexes, if they have exactly the current form and no program works on them. The note of
    /// a newer Hermes stays.
    pub(crate) fn mark_version(&self, conn: &Connection) -> rusqlite::Result<()> {
        let is_settled = self.is_in_use()
            && is_current(conn)?
            && !meta::has(conn, HIGH_WATER)?
            && !has_old_tables(conn)?
            && !is_empty_by_mistake(conn)?;
        if is_settled
            && !conn
                .prepare("SELECT 1 FROM state_meta WHERE key = ? AND value = ?")?
                .exists([VERSION_KEY, VERSION])?
        {
            meta::set(conn, VERSION_KEY, VERSION)?;
        }
        Ok(())
    }
}

fn is_current(conn: &Connection) -> rusqlite::Result<bool> {
    for (kind, name, script) in [
        ("VIRTUAL TABLE", WORDS, CURRENT_WORDS),
        ("VIEW", "messages_fts_src", CURRENT_WORDS),
        ("VIRTUAL TABLE", SUBSTRINGS, CURRENT_SUBSTRINGS),
    ] {
        let sql = stored_sql(conn, name)?;
        if !sql.is_some_and(|sql| is_from(&sql, script, kind, name)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the script makes this object. Spaces do not count, and a new name can have added quotes.
fn is_from(sql: &str, script: &str, kind: &str, name: &str) -> bool {
    let start = format!("CREATE {kind} IF NOT EXISTS {name} ");
    let Some((_, rest)) = script.split_once(&start) else {
        return false;
    };
    let body = rest.split(';').next().unwrap_or_default();
    let expected = format!("CREATE {kind} {name} {body}");
    let sql = compact(sql).replacen(&format!("\"{name}\""), name, 1);
    sql == compact(&expected)
}

fn compact(sql: &str) -> String {
    let mut text = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    for sign in ["(", ")", ","] {
        text = text
            .replace(&format!(" {sign}"), sign)
            .replace(&format!("{sign} "), sign);
    }
    text
}

/// Whether tables of an older form wait for their end.
fn has_old_tables(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare(
        r"SELECT 1 FROM sqlite_master WHERE type = 'table' AND name LIKE 'fts\_v22\_trash\_%' ESCAPE '\'",
    )?
    .exists([])
}

/// A change to the current form that did not end leaves an index without messages.
fn is_empty_by_mistake(conn: &Connection) -> rusqlite::Result<bool> {
    let has_rows = |table| {
        conn.prepare(&format!("SELECT 1 FROM {table} LIMIT 1"))?
            .exists([])
    };
    let is_empty = has_rows("messages")
        .and_then(|has_messages: bool| Ok(has_messages && !has_rows("messages_fts_docsize")?));
    match is_empty {
        Err(error) if is_operational(&error) => Ok(false),
        is_empty => is_empty,
    }
}

/// All notes that a complete new index makes wrong.
pub(super) fn delete_rebuild_notes() -> String {
    delete_notes(&[HIGH_WATER, PROGRESS]) + &delete_notes(&[OLD_HIGH_WATER])
}

#[cfg(test)]
mod tests {
    use crate::{Store, StoreOptions};

    use super::*;

    #[test]
    fn opening_replaces_a_blob_version_with_text() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let _first = Store::open(&path, StoreOptions::default())?;
        let conn = Connection::open(&path)?;
        assert_eq!(
            conn.execute(
                "UPDATE state_meta SET value = X'33' WHERE key = 'fts_storage_version'",
                []
            )?,
            1
        );
        let _second = Store::open(&path, StoreOptions::default())?;
        let version: String = conn.query_one(
            "SELECT value FROM state_meta WHERE key = 'fts_storage_version'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(version, "3");
        Ok(())
    }

    /// Such a file is from a change to the current form that did not end.
    #[test]
    fn an_index_with_another_source_is_not_the_current_form() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let _store = Store::open(&path, StoreOptions::default()).unwrap();
        let conn = Connection::open(&path).unwrap();
        assert!(is_current(&conn).unwrap());
        for change in [
            "DROP VIEW messages_fts_src; CREATE VIEW messages_fts_src AS SELECT content FROM messages",
            "DROP VIEW messages_fts_src",
        ] {
            conn.execute_batch(change).unwrap();
            assert!(!is_current(&conn).unwrap(), "{change}");
        }
    }
}
