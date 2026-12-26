//! Small values in `state_meta`, each under its own key.
//!
//! The rules are those of `SQLiteStateMetaRepository` and `StoreHolder` in Hermes.

use rusqlite::{Row, params_from_iter};

use crate::{Store, StoreError, schema::meta, sessions::local::WAIT};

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
    pub fn set_small_value(&self, key: &str, value: &str) -> Result<(), StoreError> {
        check_key(key)?;
        self.write_for(WAIT, |tx| Ok(meta::set(tx, key, value)?))
    }

    /// Saves a value only if the key still has the expected one. Returns whether it did.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be written.
    pub fn replace_small_value(
        &self,
        key: &str,
        expected: &str,
        value: &str,
    ) -> Result<bool, StoreError> {
        check_key(key)?;
        self.write_for(WAIT, |tx| Ok(meta::replace(tx, key, expected, value)?))
    }

    /// Saves a value that is made of the highest number of an admission. Each later admission has a higher number.
    /// `encode` can run more than one time. With an expected value, the key must still have it. Returns whether the
    /// value is saved.
    ///
    /// # Errors
    ///
    /// If the key is empty, or if the file cannot be written.
    pub fn set_small_value_at_admission(
        &self,
        key: &str,
        encode: impl Fn(i64) -> String,
        expected: Option<&str>,
    ) -> Result<bool, StoreError> {
        check_key(key)?;
        self.write_for(WAIT, |tx| {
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

#[cfg(test)]
mod tests {
    use std::{path::Path, thread, time::Instant};

    use rusqlite::Connection;

    use super::*;
    use crate::StoreOptions;

    fn open(home: &Path) -> Store {
        Store::open(&home.join("state.db"), StoreOptions::default()).unwrap()
    }

    fn keys(store: &Store, start: &str) -> Vec<String> {
        let found = store.small_values(start).unwrap();
        found.into_iter().map(|found| found.key).collect()
    }

    /// The cases of `tests/contracts/housekeeping/test_state_meta_contract.py` of Hermes for one value (RESULT-001).
    #[test]
    fn a_value_stays_as_it_was_saved() {
        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        let get = |key| store.small_value(key).unwrap();
        assert_eq!(get("never-set"), None);
        let json = r#"{"state": "running", "n": 3, "path": "/tmp/%_x"}"#;
        for value in ["1", "2", json, ""] {
            store.set_small_value("gate:one", value).unwrap();
            assert_eq!(get("gate:one").as_deref(), Some(value));
        }
        store.set_small_value("k_1", "underscore").unwrap();
        store.set_small_value("k%1", "percent").unwrap();
        assert_eq!(get("k_1").as_deref(), Some("underscore"));
        assert_eq!(get("k%1").as_deref(), Some("percent"));
        assert_eq!(get("k11"), None);

        let errors = [
            store.small_value("").unwrap_err(),
            store.set_small_value("", "x").unwrap_err(),
            store.replace_small_value("", "a", "b").unwrap_err(),
            store
                .set_small_value_at_admission("", |highest| highest.to_string(), None)
                .unwrap_err(),
        ];
        for error in errors {
            assert_eq!(error.to_string(), "state_meta key must be non-empty");
        }
        let error = store.small_values("").unwrap_err();
        assert_eq!(error.to_string(), "state_meta prefix must be non-empty");
    }

    /// `test_replace_writes_only_over_the_expected_value` of the same file (RESULT-001).
    #[test]
    fn a_value_is_replaced_only_if_nobody_changed_it() {
        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        let get = || store.small_value("claim:one").unwrap();
        let replace = |expected, value| store.replace_small_value("claim:one", expected, value);
        assert!(!replace("a", "b").unwrap());
        assert_eq!(get(), None);
        store.set_small_value("claim:one", "a").unwrap();
        assert!(replace("a", "b").unwrap());
        assert_eq!(get().as_deref(), Some("b"));
        assert!(!replace("a", "c").unwrap());
        assert_eq!(get().as_deref(), Some("b"));
    }

    /// In Hermes each of these changes is in the log, so another program can see that somebody wrote.
    #[test]
    fn a_value_that_stays_the_same_is_written_too() {
        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        store.set_small_value("claim:one", "a").unwrap();
        let other = Connection::open(home.path().join("state.db")).unwrap();
        let version = || -> i64 {
            other
                .query_one("PRAGMA data_version", [], |row| row.get(0))
                .unwrap()
        };
        let start = version();
        store.set_small_value("claim:one", "a").unwrap();
        let after_set = version();
        assert_ne!(after_set, start);
        assert!(store.replace_small_value("claim:one", "a", "a").unwrap());
        let after_replace = version();
        assert_ne!(after_replace, after_set);
        assert!(!store.replace_small_value("claim:one", "b", "b").unwrap());
        assert_eq!(version(), after_replace);
        assert_eq!(
            store.small_value("claim:one").unwrap().as_deref(),
            Some("a")
        );
    }

    /// `test_meta_can_capture_the_admission_boundary_on_a_conditional_write` of the same file (RESULT-001).
    #[test]
    fn a_value_can_hold_the_place_between_two_admissions() {
        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        store
            .write(|tx| {
                tx.execute(
                    "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 0)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let admit = |request: &str| {
            store
                .write(|tx| {
                    tx.execute(
                        "INSERT INTO session_admissions
                         (admission_id, request_id, principal_id, target_session_id, lineage_json, payload_json,
                          payload_digest, intent, status)
                         VALUES (?1, ?1, 'p', 's', '[]', '{}', '', 'queue', 'queued')",
                        [request],
                    )?;
                    Ok(tx.last_insert_rowid())
                })
                .unwrap()
        };
        let get = || store.small_value("goal:s").unwrap().unwrap();
        let set = |expected: Option<&str>| {
            let encode = |highest: i64| highest.to_string();
            store
                .set_small_value_at_admission("goal:s", encode, expected)
                .unwrap()
        };
        assert!(set(None));
        assert_eq!(get(), "0");
        let first = admit("first");
        assert!(set(Some("0")));
        assert_eq!(get(), first.to_string());
        let second = admit("next");
        assert!(!set(Some("0")));
        assert_eq!(get(), first.to_string());
        assert!(set(None));
        assert_eq!(get(), second.to_string());
    }

    /// `_WRITE_PATIENCE_S` in `persistence/sqlite/_holder.py` of Hermes: only a chat waits longer.
    #[test]
    fn a_save_gives_up_after_20_seconds() {
        let save: fn(&Store) -> Result<(), StoreError> = |store| store.set_small_value("k", "v");
        let replace: fn(&Store) -> Result<(), StoreError> =
            |store| store.replace_small_value("k", "v", "w").map(drop);
        let save_at_admission: fn(&Store) -> Result<(), StoreError> = |store| {
            let encode = |highest: i64| highest.to_string();
            let saved = store.set_small_value_at_admission("k", encode, None);
            saved.map(drop)
        };
        thread::scope(|scope| {
            for save in [save, replace, save_at_admission] {
                scope.spawn(move || {
                    let home = tempfile::tempdir().unwrap();
                    let store = open(home.path());
                    let other = Connection::open(home.path().join("state.db")).unwrap();
                    other.execute_batch("BEGIN IMMEDIATE").unwrap();
                    let start = Instant::now();
                    save(&store).unwrap_err();
                    let took = start.elapsed().as_secs();
                    assert!((20..40).contains(&took), "{took} s");
                });
            }
        });
    }

    /// The cases of the same file for a start (RESULT-001).
    #[test]
    fn values_come_in_the_order_of_their_first_save() {
        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        for (key, value) in [
            ("loop:s2", "b"),
            ("LOOP:x", "upper"),
            ("loop:s1", "a"),
            ("loops:x", "not one of them"),
            ("goal:s1", "g"),
            ("loop:s10", "c"),
            ("loop:s1", "a2"),
        ] {
            store.set_small_value(key, value).unwrap();
        }
        let found = store.small_values("loop:").unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|found| (found.key.as_str(), found.value.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                ("loop:s2", Some("b")),
                ("LOOP:x", Some("upper")),
                ("loop:s1", Some("a2")),
                ("loop:s10", Some("c")),
            ]
        );
        assert_eq!(keys(&store, "nothing:"), [""; 0]);

        for key in [
            "a_b",
            "axb",
            "50%",
            "500",
            "\u{c9}t\u{e9}:1",
            "\u{e9}t\u{e9}:1",
        ] {
            store.set_small_value(key, "").unwrap();
        }
        assert_eq!(keys(&store, "a_"), ["a_b"]);
        assert_eq!(keys(&store, "A_"), ["a_b"]);
        assert_eq!(keys(&store, "50%"), ["50%"]);
        assert_eq!(keys(&store, "\u{e9}T\u{e9}:"), ["\u{e9}t\u{e9}:1"]);
        assert_eq!(keys(&store, "\u{c9}t\u{e9}:"), ["\u{c9}t\u{e9}:1"]);
        assert_eq!(keys(&store, "\u{c9}T\u{c9}:"), [""; 0]);
    }

    /// `tests/persistence_sqlite/core/test_state_meta_prefix_index.py` of Hermes (RESULT-002): the limits on the index
    /// must not lose a key that `LIKE` finds. The characters are those that `LIKE` or the limits read in a special way.
    #[test]
    fn a_start_finds_the_same_keys_as_a_search_of_the_whole_table() {
        const CHARS: [char; 14] = [
            'a',
            'A',
            'b',
            ':',
            '_',
            '%',
            '\\',
            '\0',
            '\u{d7ff}',
            '\u{e000}',
            '\u{fffd}',
            '\u{fffe}',
            '\u{ffff}',
            char::MAX,
        ];
        let longer = |texts: &[String]| -> Vec<String> {
            let texts = texts.iter();
            texts
                .flat_map(|text| CHARS.map(|char| format!("{text}{char}")))
                .collect()
        };
        let one = longer(&[String::new()]);
        let two = longer(&one);
        let mut all = [one.as_slice(), &two, &longer(&two)].concat();
        // The order of the table is not the order of the index.
        all.sort_by_key(|key| key.chars().rev().collect::<String>());

        let home = tempfile::tempdir().unwrap();
        let store = open(home.path());
        store
            .write(|tx| {
                let mut insert = tx.prepare("INSERT INTO state_meta VALUES (?, '')")?;
                for key in &all {
                    insert.execute([key])?;
                }
                Ok(())
            })
            .unwrap();
        for start in one.iter().chain(&two) {
            let escaped = start
                .replace('\\', r"\\")
                .replace('%', r"\%")
                .replace('_', r"\_");
            let expected: Vec<String> = store
                .read(|conn| {
                    let mut query = conn.prepare(
                        "SELECT key FROM state_meta WHERE key LIKE ? ESCAPE '\\' ORDER BY rowid",
                    )?;
                    let keys = query.query_map([format!("{escaped}%")], |row| row.get(0))?;
                    Ok(keys.collect::<Result<_, _>>()?)
                })
                .unwrap();
            assert_eq!(keys(&store, start), expected, "{start:?}");
        }
        assert!(keys(&store, "a").len() > 100);
    }

    /// `test_two_scopes_route_through_one_instance_and_stay_isolated` in `tests/contracts/core/test_spine_smoke.py`,
    /// and `test_list_prefix_is_scope_isolated` (PROF-004).
    #[test]
    fn two_profiles_have_different_values_for_one_key() {
        let homes = [(), ()].map(|()| tempfile::tempdir().unwrap());
        let [one, two] = homes.each_ref().map(|home| open(home.path()));
        one.set_small_value("shared", "one").unwrap();
        one.set_small_value("shared:only", "one").unwrap();
        two.set_small_value("shared", "two").unwrap();
        two.set_small_value("shared", "two again").unwrap();
        assert_eq!(one.small_value("shared").unwrap().as_deref(), Some("one"));
        assert_eq!(
            two.small_value("shared").unwrap().as_deref(),
            Some("two again")
        );
        assert_eq!(keys(&one, "shared"), ["shared", "shared:only"]);
        assert_eq!(keys(&two, "shared"), ["shared"]);
    }
}
