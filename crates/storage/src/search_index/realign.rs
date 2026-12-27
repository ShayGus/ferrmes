//! Gives the word index its present source.
//!
//! Before version 3 of its form, the index had only the start of a long tool result, but it read the complete one from the
//! messages. So the two did not fit together, and `SQLite` found damage. Now a view gives the index exactly the text that
//! is in it.

use std::time::Instant;

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::warn;

use crate::{
    hermes_format::{LOG, show_path},
    schema::meta,
};

use super::{
    HIGH_WATER, OLD_HIGH_WATER, Place, SUBSTRINGS, SearchIndex, WORD_TRIGGERS, WORDS,
    form::{
        CURRENT_WORDS, Form, VERSION, WORD_SOURCE, delete_rebuild_notes, has_old_word_source,
        is_known_word_index,
    },
    is_missing, probe, stored_sql,
};

/// Why the index must be made again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
    OldSource,
    /// Only an older Hermes writes this note. It can have written into the index since then.
    OldNote,
}

impl Reason {
    fn find(conn: &Connection) -> rusqlite::Result<Option<Self>> {
        let sql = stored_sql(conn, WORDS)?;
        if has_old_word_source(conn)? || sql.is_some_and(|sql| !sql.contains(WORD_SOURCE)) {
            return Ok(Some(Self::OldSource));
        }
        Ok(meta::has(conn, OLD_HIGH_WATER)?.then_some(Self::OldNote))
    }
}

impl SearchIndex {
    pub(super) fn realign(&mut self, conn: &Connection, place: Place<'_>) -> rusqlite::Result<()> {
        if !is_known_word_index(conn)? || Reason::find(conn)?.is_none() {
            return Ok(());
        }
        // In an empty file there is nothing to fill, so nobody must wait. But a message can come at this moment.
        if !has_messages(conn)? && make_again(conn, place, false)? {
            return Ok(());
        }
        self.fill_alone(conn, place, || make_again(conn, place, true).map(|_| ()))
    }
}

fn has_messages(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM messages LIMIT 1")?.exists([])
}

/// Returns `false` if the file has messages, and this program may not fill the index.
fn make_again(conn: &Connection, place: Place<'_>, may_fill: bool) -> rusqlite::Result<bool> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    // Another program can have done it while this one waited.
    let Some(reason) = Reason::find(&tx)? else {
        return Ok(true);
    };
    let has_messages = has_messages(&tx)?;
    if has_messages && !may_fill {
        return Ok(false);
    }
    let start = Instant::now();
    let is_source_old = has_old_word_source(&tx)?;
    for trigger in WORD_TRIGGERS {
        tx.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}"))?;
    }
    tx.execute_batch("DROP TABLE IF EXISTS messages_fts")?;
    if is_source_old {
        tx.execute_batch(&format!("DROP VIEW {WORD_SOURCE}"))?;
    }
    tx.execute_batch(CURRENT_WORDS)?;
    if has_messages {
        tx.execute_batch(&Form::Current.fill(WORDS))?;
        // The notes below are about both indexes. Without them, nobody would complete the other one.
        if meta::has(&tx, HIGH_WATER)? {
            match probe(&tx, SUBSTRINGS) {
                Err(error) if is_missing(&error) => {}
                result => {
                    result?;
                    tx.execute_batch(&Form::Current.fill(SUBSTRINGS))?;
                }
            }
        }
    }
    tx.execute_batch(&delete_rebuild_notes())?;
    if reason == Reason::OldNote && has_messages {
        warn!(
            target: LOG,
            "{} carried the tool-row high-water marker that only Hermes releases older than FTS storage v{VERSION} write; \
             rebuilt messages_fts from the aligned projection in {:.1}s. Downgrading is unsupported.",
            show_path(&place.database),
            start.elapsed().as_secs_f64(),
        );
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use crate::{Store, StoreOptions, search_index::lock_rebuild};

    use super::*;

    /// As in `test_an_opener_that_waited_for_admission_skips_the_rebuild_a_peer_finished` of Hermes.
    #[test]
    fn a_program_that_waited_does_not_fill_the_index_again() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || Store::open_alone(&path, StoreOptions::default()).unwrap();
        drop(open());
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO sessions (id, source, started_at) VALUES ('s', 'cli', 1);
             INSERT INTO messages (session_id, role, content, timestamp) VALUES ('s', 'user', 'word', 1);
             INSERT INTO messages_fts(messages_fts) VALUES ('delete-all')",
        )
        .unwrap();
        for (is_done, expected) in [(true, 0), (false, 1)] {
            meta::set(&conn, OLD_HIGH_WATER, "1").unwrap();
            let lock = lock_rebuild(&path, Duration::ZERO).unwrap();
            thread::scope(|scope| {
                let opener = scope.spawn(|| drop(open()));
                thread::sleep(Duration::from_millis(300));
                assert!(!opener.is_finished());
                if is_done {
                    meta::delete(&conn, OLD_HIGH_WATER).unwrap();
                }
                drop(lock);
            });
            // Only a new index has the word.
            let sql = "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'word'";
            let found: i64 = conn.query_one(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, expected);
            assert!(!meta::has(&conn, OLD_HIGH_WATER).unwrap());
        }
    }
}
