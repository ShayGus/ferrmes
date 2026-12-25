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
    let renamed = rename_tables(&tx);
    tx.execute_batch("PRAGMA legacy_alter_table=OFF")?;
    renamed?;
    tx.commit()?;
    Ok(true)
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
