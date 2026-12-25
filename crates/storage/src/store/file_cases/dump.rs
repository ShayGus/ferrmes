//! Everything in a file, as `dump` of `test-kit/store_oracle.py` shows it.

use std::path::Path;

use regex::Regex;
use rusqlite::{Connection, types::ValueRef};
use serde_json::{Map, Value, json};

use super::cell;

/// All later times are from this test run.
const NOW: f64 = 1.79e9;

pub(super) fn dump(path: &Path) -> rusqlite::Result<Value> {
    let inner = Regex::new(
        r"^((messages_fts|messages_fts_trigram|messages_fts_cjk)_(data|idx|content|docsize|config)|sqlite_.*)$",
    )
    .unwrap();
    let is_inner = |name: &str| inner.is_match(name);
    let new = Connection::open_in_memory()?;
    new.execute_batch(include_str!("../../../tests/hermes/tables.sql"))?;
    let conn = Connection::open(path)?;
    let [expected, stored] = [objects(&new)?, objects(&conn)?];

    let mut different = Map::new();
    for (name, sql) in &stored {
        if expected.get(name) != Some(sql) && !is_inner(name) {
            different.insert(name.clone(), sql.clone());
        }
    }
    for name in expected.keys() {
        if !stored.contains_key(name) && !is_inner(name) {
            different.insert(name.clone(), Value::Null);
        }
    }
    let names = |start: &'static str| {
        let of_kind = move |sql: &Value| sql.as_str().unwrap().starts_with(start);
        stored
            .iter()
            .filter(move |(_, sql)| of_kind(sql))
            .map(|(name, _)| name)
    };
    let mut rows = Map::new();
    let tables = names("CREATE TABLE").filter(|name| !is_inner(name));
    for table in tables.filter(|name| !name.starts_with("fts_v22_trash_")) {
        let found = rows_of(&conn, table)?;
        if !found.is_empty() {
            rows.insert(table.clone(), found.into());
        }
    }
    let mut indexes = Map::new();
    // Nobody has the tokenizer of the index for Chinese text.
    for index in names("CREATE VIRTUAL TABLE").filter(|name| *name != "messages_fts_cjk") {
        indexes.insert(index.clone(), words_of(&conn, index)?);
    }
    Ok(json!({"objects": different, "rows": rows, "indexes": indexes}))
}

fn objects(conn: &Connection) -> rusqlite::Result<Map<String, Value>> {
    conn.prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL")?
        .query_map([], |row| Ok((row.get(0)?, cell(row.get_ref(1)?))))?
        .collect()
}

fn rows_of(conn: &Connection, table: &str) -> rusqlite::Result<Vec<Value>> {
    let mut query = conn.prepare(&format!("SELECT * FROM \"{table}\" ORDER BY rowid"))?;
    let columns: Vec<_> = query.column_names().map(ToString::to_string).collect();
    query
        .query_map([], |row| {
            let mut values = Map::new();
            for (place, column) in columns.iter().enumerate() {
                let value = match row.get_ref(place)? {
                    ValueRef::Null => continue,
                    ValueRef::Real(number) if number > NOW => "now".into(),
                    value => cell(value),
                };
                values.insert(column.clone(), value);
            }
            let is_new = values.get("timestamp").is_some_and(|time| time == "now");
            if is_new && let Some(identity) = values.get_mut("display_identity") {
                *identity = "from now".into();
            }
            Ok(values.into())
        })?
        .collect()
}

/// How many words an index has, from how many messages, and if they are the words of the messages.
fn words_of(conn: &Connection, index: &str) -> rusqlite::Result<Value> {
    conn.execute_batch(&format!(
        "CREATE VIRTUAL TABLE temp.words USING fts5vocab(main, {index}, instance)"
    ))?;
    let [words, messages]: [i64; 2] = conn.query_one(
        "SELECT COUNT(*), COUNT(DISTINCT doc) FROM temp.words",
        [],
        |row| Ok([row.get(0)?, row.get(1)?]),
    )?;
    conn.execute_batch("DROP TABLE temp.words")?;
    let check = conn.execute(
        &format!("INSERT INTO {index}({index}, rank) VALUES('integrity-check', 1)"),
        [],
    );
    let result = check.map_or_else(
        |error| crate::error::sqlite_message(&error),
        |_| "right".to_owned(),
    );
    Ok(json!([words, messages, result]))
}
