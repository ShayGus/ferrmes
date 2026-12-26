//! Adds columns that a newer Hermes has and the file does not.

use std::{
    fs, io,
    path::Path,
    sync::{Mutex, PoisonError},
};

use indexmap::IndexMap;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use tracing::{debug, warn};

use crate::{
    StoreError,
    error::{if_it_works, is_operational, sqlite_message},
    hermes_format::{LOG, python_json},
};

use super::DECLARED;

/// The columns of each table, with the text that adds each of them.
type Tables = IndexMap<String, IndexMap<String, String>>;

/// `cache/schema_columns.json` of the home. Hermes reads it too.
#[derive(Deserialize, Serialize)]
struct Cache {
    /// The hash of the script that the tables are from.
    schema_hash: String,
    tables: Tables,
}

pub(super) fn add_missing(conn: &Connection, folder: &Path) -> Result<(), StoreError> {
    for (table, declared) in expected(folder)? {
        // The script makes a missing table with all of its columns.
        let present = if_it_works(columns(conn, &table))?;
        let Some(present) = present.filter(|columns| !columns.is_empty()) else {
            continue;
        };
        for (column, definition) in declared {
            if present.contains_key(&column) {
                continue;
            }
            let name = column.replace('"', "\"\"");
            let added = conn.execute(
                &format!("ALTER TABLE \"{table}\" ADD COLUMN \"{name}\" {definition}"),
                [],
            );
            let Err(error) = added else {
                continue;
            };
            let message = sqlite_message(&error);
            let is_operational = is_operational(&error);
            match error.into() {
                StoreError::Sqlite(_) if message.to_lowercase().contains("duplicate column") => {
                    debug!(target: LOG, "reconcile {table}.{column}: {message}");
                }
                StoreError::Sqlite(_) if is_operational => warn!(
                    target: LOG,
                    "reconcile {table}.{column} failed; store remains behind SCHEMA_SQL: {message}",
                ),
                error => return Err(error),
            }
        }
    }
    Ok(())
}

/// Hermes reads or makes the list for these checks one time for each program, in the home of the first reader.
static FOR_CHECKS: Mutex<Option<Tables>> = Mutex::new(None);

/// Refuses a file that lacks a table or a column. The error is the one of `SQLite` for the first of them.
pub(crate) fn check(conn: &Connection, folder: &Path) -> Result<(), StoreError> {
    check_with(&FOR_CHECKS, conn, folder)
}

fn check_with(
    known: &Mutex<Option<Tables>>,
    conn: &Connection,
    folder: &Path,
) -> Result<(), StoreError> {
    let quoted = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
    let tables = match &mut *known {
        Some(tables) => tables,
        none => {
            let mut tables = expected(folder)?;
            tables.sort_unstable_keys();
            none.insert(tables)
        }
    };
    for (table, columns) in tables {
        let table = quoted(table);
        // `SQLite` takes an unknown name in quotes as a text, but not after the name of a table.
        let columns: Vec<_> = columns
            .keys()
            .map(|column| format!("{table}.{}", quoted(column)))
            .collect();
        let look = format!("SELECT {} FROM {table} LIMIT 0", columns.join(", "));
        let Err(error) = conn.prepare(&look) else {
            continue;
        };
        let message = sqlite_message(&error);
        let is_missing = ["no such table", "no such column"]
            .iter()
            .any(|start| message.to_lowercase().contains(start));
        return Err(if is_missing && is_operational(&error) {
            StoreError::MissingParts(message)
        } else {
            error.into()
        });
    }
    Ok(())
}

fn expected(folder: &Path) -> rusqlite::Result<Tables> {
    let path = folder.join("cache").join("schema_columns.json");
    let schema_hash = base16ct::lower::encode_string(&Sha256::digest(DECLARED));
    let cache = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Cache>(&bytes).ok());
    if let Some(cache) = cache
        && cache.schema_hash == schema_hash
    {
        return Ok(cache.tables);
    }
    let cache = Cache {
        schema_hash,
        tables: declared()?,
    };
    // Without the file, the next open does the same work again.
    save(&path, &cache).ok();
    Ok(cache.tables)
}

/// Runs the script in a database in memory, because only `SQLite` reads its own language without a mistake.
fn declared() -> rusqlite::Result<Tables> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(DECLARED)?;
    conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )?
    .query_map([], |row| row.get::<_, String>(0))?
    .map(|table| {
        let table = table?;
        let columns = columns(&conn, &table)?;
        Ok((table, columns))
    })
    .collect()
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<IndexMap<String, String>> {
    let mut columns = IndexMap::new();
    conn.pragma(None, "table_info", table, |row| {
        let mut definition = Vec::new();
        let kind: String = row.get("type")?;
        if !kind.is_empty() {
            definition.push(kind);
        }
        if row.get("notnull")? && row.get::<_, u32>("pk")? == 0 {
            definition.push("NOT NULL".to_owned());
        }
        if let Some(default) = row.get::<_, Option<String>>("dflt_value")? {
            definition.push(format!("DEFAULT {default}"));
        }
        columns.insert(row.get("name")?, definition.join(" "));
        Ok(())
    })?;
    Ok(columns)
}

/// Another program can read the file at any time, so it gets a complete one.
fn save(path: &Path, cache: &Cache) -> io::Result<()> {
    let folder = path.parent().unwrap_or(path);
    fs::create_dir_all(folder)?;
    let file = NamedTempFile::with_prefix_in(".schema_columns.", folder)?;
    fs::write(&file, python_json(cache))?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `_READ_PROBE_STATEMENTS` in `persistence/sqlite/_schema.py` of Hermes. Hermes answered the same for two homes.
    #[test]
    fn only_the_first_look_of_a_program_saves_the_list() -> Result<(), Box<dyn std::error::Error>> {
        let homes = [tempfile::tempdir()?, tempfile::tempdir()?];
        let known = Mutex::new(None);
        for home in &homes {
            let conn = Connection::open_in_memory()?;
            let error = check_with(&known, &conn, home.path()).unwrap_err();
            assert_eq!(error.to_string(), "no such table: async_delegations");
        }
        let has_list = homes.map(|home| home.path().join("cache/schema_columns.json").exists());
        assert_eq!(has_list, [true, false]);
        Ok(())
    }

    #[test]
    fn cached_columns_cannot_run_a_second_statement() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("CREATE TABLE t (a); INSERT INTO t VALUES (1)")?;
        let path = home.path().join("cache/schema_columns.json");
        expected(home.path())?;
        let mut cache: Cache = serde_json::from_slice(&fs::read(&path)?)?;
        cache
            .tables
            .entry("t".into())
            .or_default()
            .insert("b".into(), "TEXT; DELETE FROM t".into());
        save(&path, &cache)?;
        let error = add_missing(&conn, home.path()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "You can only execute one statement at a time."
        );
        assert_eq!(
            conn.query_one("SELECT a FROM t", [], |row| row.get::<_, i64>(0))?,
            1
        );
        assert!(!columns(&conn, "t")?.contains_key("b"));
        Ok(())
    }
}
