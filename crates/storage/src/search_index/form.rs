//! The forms that the indexes had in the versions of Hermes.

use rusqlite::Connection;

use crate::{error::is_operational, schema::meta};

use super::{
    HIGH_WATER, OLD_HIGH_WATER, PROGRESS, SUBSTRINGS, SearchIndex, WORDS, is_missing, probe,
    stored_sql,
};

pub(super) const CURRENT_WORDS: &str = include_str!("word_index.sql");
pub(super) const CURRENT_SUBSTRINGS: &str = include_str!("substring_index.sql");
const OLD_WORDS: &str = include_str!("old_word_index.sql");
const OLD_SUBSTRINGS: &str = include_str!("old_substring_index.sql");

/// The view that the word index reads.
pub(super) const WORD_SOURCE: &str = "messages_fts_src";
const SUBSTRING_SOURCE: &str = "messages_fts_trigram_src";

/// The forms that older versions of Hermes made. An index with another form can be from a newer Hermes, so it stays.
const OLD_WORD_FORMS: [&str; 3] = [
    "CREATE VIRTUAL TABLE messages_fts USING fts5(content,content=messages,content_rowid=id)",
    "CREATE VIRTUAL TABLE messages_fts USING fts5(content)",
    "CREATE VIRTUAL TABLE messages_fts USING fts5(content,tool_name,tool_calls,content='messages',content_rowid='id')",
];
const OLD_SUBSTRING_FORMS: [&str; 2] = [
    "CREATE VIRTUAL TABLE messages_fts_trigram USING fts5(content,content=messages,content_rowid=id,tokenize='trigram')",
    "CREATE VIRTUAL TABLE messages_fts_trigram USING fts5(content,tokenize='trigram')",
];

/// In `state_meta`: the version of the indexes, and the version that Hermes v1.0.8 makes.
pub(super) const VERSION_KEY: &str = "fts_storage_version";
pub(crate) const VERSION: &str = "3";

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

    /// Makes the tables, views and triggers that are missing.
    pub(super) fn make(self, conn: &Connection) -> rusqlite::Result<()> {
        for (table, script) in [(WORDS, self.words()), (SUBSTRINGS, self.substrings())] {
            if let Err(error) = probe(conn, table)
                && !is_missing(&error)
            {
                return Err(error);
            }
            conn.execute_batch(script)?;
        }
        Ok(())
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

/// Whether each index that is there has exactly the present form.
pub(super) fn is_current(conn: &Connection) -> rusqlite::Result<bool> {
    let words = stored_form(conn, WORDS)?;
    let substrings = stored_form(conn, SUBSTRINGS)?;
    let is_other = |stored: &Option<String>, expected: String| {
        stored.as_ref().is_some_and(|stored| *stored != expected)
    };
    if is_other(&words, table_form(CURRENT_WORDS, WORDS))
        || is_other(&substrings, table_form(CURRENT_SUBSTRINGS, SUBSTRINGS))
    {
        return Ok(false);
    }
    Ok(words.is_none() || stored_form(conn, WORD_SOURCE)?.as_ref() == Some(&source_form()))
}

/// Whether an index has an older form that only the user changes, because it takes long.
pub(crate) fn waits_for_user(conn: &Connection) -> rusqlite::Result<bool> {
    let words = stored_form(conn, WORDS)?;
    let substrings = stored_form(conn, SUBSTRINGS)?;
    Ok(words.is_some_and(|form| !form.contains("tool_name"))
        || substrings.is_some_and(|form| {
            OLD_SUBSTRING_FORMS.contains(&form.as_str()) || has_tool_calls(&form)
        }))
}

/// Whether the substring index has the tool calls too, as in the first version of its form.
pub(super) fn has_calls_in_substrings(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(stored_sql(conn, SUBSTRINGS)?.is_some_and(|sql| has_tool_calls(&sql)))
}

fn has_tool_calls(sql: &str) -> bool {
    sql.to_lowercase().contains("tool_calls")
}

/// Whether this Hermes or an older one made the word index.
pub(super) fn is_known_word_index(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(stored_form(conn, WORDS)?.is_some_and(|form| {
        OLD_WORD_FORMS.contains(&form.as_str()) || form == table_form(CURRENT_WORDS, WORDS)
    }))
}

/// Whether the view of the word index is there, but with another text.
pub(super) fn has_old_word_source(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(stored_form(conn, WORD_SOURCE)?.is_some_and(|form| form != source_form()))
}

fn source_form() -> String {
    form_in(CURRENT_WORDS, "VIEW", WORD_SOURCE)
}

fn table_form(script: &str, name: &str) -> String {
    form_in(script, "VIRTUAL TABLE", name)
}

/// The text that the script leaves in the file for this object. Spaces do not count.
fn form_in(script: &str, kind: &str, name: &str) -> String {
    let body = body_in(script, kind, name);
    compact(&format!("CREATE {kind} {name} {body}"))
}

fn body_in<'a>(script: &'a str, kind: &str, name: &str) -> &'a str {
    let start = format!("CREATE {kind} IF NOT EXISTS {name} ");
    let rest = script.split_once(&start).map_or("", |(_, rest)| rest);
    rest.split(';').next().unwrap_or_default()
}

/// Adds the messages `m` between two ids to an index of the present form. The rules for them are those of the present
/// view. The file can still have an older one.
pub(super) fn fill_between(index: &str) -> String {
    let (script, view, columns) = if index == WORDS {
        (CURRENT_WORDS, WORD_SOURCE, "content, tool_name, tool_calls")
    } else {
        (CURRENT_SUBSTRINGS, SUBSTRING_SOURCE, "content, tool_name")
    };
    let query = body_in(script, "VIEW", view).trim_start_matches("AS");
    format!(
        "INSERT INTO {index}(rowid, {columns}) SELECT id, {columns} FROM ({query}) m WHERE m.id > ?1 AND m.id <= ?2"
    )
}

/// The text of an object in the file. Spaces do not count, and a new name can have added quotes.
fn stored_form(conn: &Connection, name: &str) -> rusqlite::Result<Option<String>> {
    let sql = stored_sql(conn, name)?;
    Ok(sql.map(|sql| compact(&sql).replacen(&format!("\"{name}\""), name, 1)))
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

/// The names of old tables start with this. A large table needs minutes to go away, so it waits under another name.
pub(super) const OLD_TABLE: &str = "fts_v22_trash_";

/// Whether tables of an older form wait for their end.
pub(super) fn has_old_tables(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(!old_tables(conn)?.is_empty())
}

pub(super) fn old_tables(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE ? ESCAPE '\\'")?
        .query_map([format!("{}%", OLD_TABLE.replace('_', "\\_"))], |row| {
            row.get(0)
        })?
        .collect()
}

/// A change to the current form that did not end leaves an index without messages.
pub(super) fn is_empty_by_mistake(conn: &Connection) -> rusqlite::Result<bool> {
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
        let _first = Store::open_alone(&path, StoreOptions::default())?;
        let conn = Connection::open(&path)?;
        assert_eq!(
            conn.execute(
                "UPDATE state_meta SET value = X'33' WHERE key = 'fts_storage_version'",
                []
            )?,
            1
        );
        let _second = Store::open_alone(&path, StoreOptions::default())?;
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
        let _store = Store::open_alone(&path, StoreOptions::default()).unwrap();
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
