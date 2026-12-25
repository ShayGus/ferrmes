//! The index for Chinese text that an earlier Hermes had.
//!
//! It needs a tokenizer from a library of its own, and no program loads that library any more. So its triggers stop each
//! new message.

use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::{INNER_TABLES, form::OLD_TABLE};

const INDEX: &str = "messages_fts_cjk";
const TRIGGERS: [&str; 3] = [
    "messages_fts_cjk_insert",
    "messages_fts_cjk_delete",
    "messages_fts_cjk_update",
];

pub(crate) fn has_retired(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare(
        "SELECT 1 FROM sqlite_master WHERE name IN ('messages_fts_cjk_insert', 'messages_fts_cjk_delete',
             'messages_fts_cjk_update', 'messages_fts_cjk_src', 'messages_fts_cjk', 'messages_fts_cjk_content',
             'messages_fts_cjk_data', 'messages_fts_cjk_docsize', 'messages_fts_cjk_idx', 'messages_fts_cjk_config')
         LIMIT 1",
    )?
    .exists([])
}

/// Returns `true` if there was something of the index. Its tables get new names, because it takes long to delete them.
pub(crate) fn remove_retired(conn: &Connection) -> rusqlite::Result<bool> {
    if !has_retired(conn)? {
        return Ok(false);
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    // Another program can have done it while this one waited.
    if !has_retired(&tx)? {
        return Ok(false);
    }
    remove(&tx)?;
    tx.commit()?;
    Ok(true)
}

fn remove(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    for trigger in TRIGGERS {
        tx.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}"))?;
    }
    // `DROP TABLE` would need the tokenizer.
    tx.execute_batch(
        "DROP VIEW IF EXISTS messages_fts_cjk_src;
         DELETE FROM state_meta
         WHERE key IN ('fts_cjk_stale', 'fts_cjk_rebuild_high_water', 'fts_cjk_rebuild_progress');
         PRAGMA writable_schema=ON;
         DELETE FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts_cjk';
         PRAGMA writable_schema=RESET;
         PRAGMA legacy_alter_table=ON;",
    )?;
    let renamed = rename_tables(tx);
    tx.execute_batch("PRAGMA legacy_alter_table=OFF")?;
    renamed
}

/// With the older rules for a new name, `SQLite` does not read all other triggers and indexes again.
fn rename_tables(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    for part in INNER_TABLES {
        let table = format!("{INDEX}_{part}");
        let is_there = tx
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?")?
            .exists([&table])?;
        if is_there {
            tx.execute_batch(&format!("ALTER TABLE {table} RENAME TO {OLD_TABLE}{table}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{path::Path, thread, time::Duration};

    use crate::{
        Store, StoreOptions,
        repair::{Health, check},
        testing::with_chinese_index,
    };

    use super::*;

    fn open(path: &Path) -> Connection {
        Connection::open(path).unwrap()
    }

    /// The first program holds the file, and the second one wants to do the same.
    #[test]
    fn a_program_that_waited_finds_nothing_to_remove() {
        let home = tempfile::tempdir().unwrap();
        let path = with_chinese_index(home.path());
        let first = open(&path);
        let tx = Transaction::new_unchecked(&first, TransactionBehavior::Immediate).unwrap();
        remove(&tx).unwrap();
        thread::scope(|scope| {
            let second = scope.spawn(|| remove_retired(&open(&path)));
            thread::sleep(Duration::from_millis(200));
            assert!(!second.is_finished());
            tx.commit().unwrap();
            assert_eq!(second.join().unwrap(), Ok(false));
        });
        assert_eq!(has_retired(&first), Ok(false));
        assert!(Store::open(&path, StoreOptions::default()).is_ok());
    }

    #[test]
    fn a_failure_leaves_the_file_as_it_was() {
        let home = tempfile::tempdir().unwrap();
        let conn = open(&with_chinese_index(home.path()));
        let objects = || -> Vec<(String, Option<String>)> {
            let mut query = conn.prepare("SELECT name, sql FROM sqlite_master").unwrap();
            let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
            rows.unwrap().map(Result::unwrap).collect()
        };
        conn.execute_batch("CREATE TABLE fts_v22_trash_messages_fts_cjk_docsize (a)")
            .unwrap();
        let before = objects();
        remove_retired(&conn).unwrap_err();
        assert_eq!(objects(), before);
        assert!(conn.is_autocommit());
        let is_legacy: bool = conn
            .pragma_query_value(None, "legacy_alter_table", |row| row.get(0))
            .unwrap();
        assert!(!is_legacy);
    }

    /// `SQLite` must not read the triggers of the other index again.
    #[test]
    fn another_index_without_its_tokenizer_does_not_matter() {
        let home = tempfile::tempdir().unwrap();
        let path = with_chinese_index(home.path());
        open(&path)
            .execute_batch(
                "PRAGMA writable_schema=ON;
                 UPDATE sqlite_master SET sql = replace(sql, '=''trigram', '=''missing')
                 WHERE name = 'messages_fts_trigram';
                 PRAGMA writable_schema=RESET;",
            )
            .unwrap();
        assert_eq!(remove_retired(&open(&path)), Ok(true));
        assert_eq!(has_retired(&open(&path)), Ok(false));
    }

    /// A check of a large file needs minutes, and the gateway must save its messages in this time.
    #[test]
    fn a_program_can_write_during_the_check() {
        let home = tempfile::tempdir().unwrap();
        let path = with_chinese_index(home.path());
        let writer = open(&path);
        writer.busy_timeout(Duration::ZERO).unwrap();
        thread::scope(|scope| {
            let checks = scope.spawn(|| [(); 5].map(|()| check(&path)));
            while !checks.is_finished() {
                writer
                    .execute_batch("INSERT OR REPLACE INTO state_meta VALUES ('note', random())")
                    .unwrap();
            }
            let checks = checks.join().unwrap();
            assert!(checks.iter().all(|health| *health == Health::Works));
        });
    }
}
