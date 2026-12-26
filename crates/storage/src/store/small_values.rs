//! Small values in `state_meta`, each under its own key.
//!
//! The rules are those of `SQLiteStateMetaRepository` and `StoreHolder` in Hermes.

use rusqlite::{Row, params_from_iter};

use crate::{Store, StoreError, schema::meta};

/// A key and its value, from [`Store::small_values`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmallValue {
    pub key: String,
    /// Another program can write a row without a value.
    pub value: Option<String>,
}

impl SmallValue {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            key: row.get("key")?,
            value: row.get("value")?,
        })
    }
}

impl Store {
    /// The value of a key, or `None` if nobody saved one.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be read.
    #[track_caller]
    pub fn small_value(&self, key: &str) -> Result<Option<String>, StoreError> {
        check_key(key)?;
        // The connection that writes: a reader does not see a change that is not committed yet.
        self.lease()?
            .holder
            .with_free_writer("meta read", |writer| Ok(meta::get(writer.conn, key)?))
    }

    /// Saves a value. It takes the place of an earlier one.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be written.
    #[track_caller]
    pub fn set_small_value(&self, key: &str, value: &str) -> Result<(), StoreError> {
        check_key(key)?;
        self.write(|tx| Ok(meta::set(tx, key, value)?))
    }

    /// Saves a value only if the key still has the expected one. Returns whether it did.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be written.
    #[track_caller]
    pub fn replace_small_value(
        &self,
        key: &str,
        expected: &str,
        value: &str,
    ) -> Result<bool, StoreError> {
        check_key(key)?;
        self.write(|tx| Ok(meta::replace(tx, key, expected, value)?))
    }

    /// Saves a value that is made of the highest number of an admission. Each later admission has a higher number.
    /// `encode` can run more than one time. With an expected value, the key must still have it. Returns whether the
    /// value is saved.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be written.
    #[track_caller]
    pub fn set_small_value_at_admission(
        &self,
        key: &str,
        encode: impl Fn(i64) -> String,
        expected: Option<&str>,
    ) -> Result<bool, StoreError> {
        check_key(key)?;
        self.write(|tx| {
            let highest = tx.query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM session_admissions",
                [],
                |row| row.get(0),
            )?;
            let value = encode(highest);
            if let Some(expected) = expected {
                return Ok(meta::replace(tx, key, expected, &value)?);
            }
            meta::set(tx, key, &value)?;
            Ok(true)
        })
    }

    /// All keys that start with this text, in the order of their first save. `A` to `Z` also match in lower case, and
    /// the other way around.
    ///
    /// # Errors
    ///
    /// If the start is empty, or if the file cannot be read.
    #[track_caller]
    pub fn small_values(&self, start: &str) -> Result<Vec<SmallValue>, StoreError> {
        if start.is_empty() {
            return Err(StoreError::EmptyKey("prefix"));
        }
        let pattern = like_start(start);
        let ranges = key_ranges(start);
        self.read(|conn| {
            const ALL: &str =
                "SELECT rowid, key, value FROM state_meta WHERE key LIKE ? ESCAPE '\\'";
            if ranges.is_empty() {
                let mut statement = conn.prepare(ALL)?;
                let rows = statement.query_map([&pattern], SmallValue::from_row)?;
                return Ok(rows.collect::<Result<_, _>>()?);
            }
            let bounds = vec!["(key >= ? AND key < ?)"; ranges.len()].join(" OR ");
            let values = ranges.iter().flat_map(|(from, to)| [from, to]);
            let mut statement = conn.prepare(&format!("{ALL} AND ({bounds})"))?;
            let mut rows = statement
                .query_map(
                    params_from_iter(std::iter::once(&pattern).chain(values)),
                    |row| Ok((row.get::<_, i64>("rowid")?, SmallValue::from_row(row)?)),
                )?
                .collect::<Result<Vec<_>, _>>()?;
            // With an `ORDER BY rowid`, SQLite reads the whole table and not the index.
            rows.sort_by_key(|(place, _)| *place);
            Ok(rows.into_iter().map(|(_, value)| value).collect())
        })
    }

    /// The saved names of a chat in a relay.
    ///
    /// # Errors
    ///
    /// If the file cannot be read.
    pub fn chat_labels(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.small_value(key)
    }

    /// Saves the names of a chat in a relay.
    ///
    /// # Errors
    ///
    /// If the file cannot be written.
    pub fn record_chat_labels(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.set_small_value(key, value)
    }
}

fn check_key(key: &str) -> Result<(), StoreError> {
    if key.is_empty() {
        return Err(StoreError::EmptyKey("key"));
    }
    Ok(())
}

/// A pattern for `LIKE` with `ESCAPE '\'`.
fn like_start(start: &str) -> String {
    let mut pattern = String::with_capacity(start.len() + 1);
    for char in start.chars() {
        if matches!(char, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(char);
    }
    pattern.push('%');
    pattern
}

/// The parts of the index that can have a match, because `LIKE` alone reads the whole table. They can have more than
/// the matches. An empty list means that no limit is possible.
fn key_ranges(start: &str) -> Vec<(String, String)> {
    const MOST_RANGES: usize = 16;
    const MOST_CHARS: usize = 64;

    let mut starts = vec![String::new()];
    let mut limited = Vec::new();
    for char in start.chars().take(MOST_CHARS) {
        // `LIKE` stops at a NUL, and reads U+FFFE and U+FFFF as U+FFFD.
        if char == '\0' || ('\u{FFFD}'..='\u{FFFF}').contains(&char) {
            break;
        }
        let forms = if char.is_ascii_alphabetic() {
            vec![char.to_ascii_lowercase(), char.to_ascii_uppercase()]
        } else {
            vec![char]
        };
        if starts.len() * forms.len() > MOST_RANGES {
            break;
        }
        starts = starts
            .iter()
            .flat_map(|start| forms.iter().map(move |form| format!("{start}{form}")))
            .collect();
        if char != char::MAX {
            limited.clone_from(&starts);
        }
    }
    limited
        .into_iter()
        .filter_map(|start| Some((start.clone(), text_after(&start)?)))
        .collect()
}

/// The first text after all texts with this start.
fn text_after(start: &str) -> Option<String> {
    let last = start.chars().next_back()?;
    // The range skips the numbers that are no characters.
    let next = (last..=char::MAX).nth(1)?;
    let kept = &start[..start.len() - last.len_utf8()];
    Some(format!("{kept}{next}"))
}
