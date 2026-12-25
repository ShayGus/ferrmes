//! Takes damaged indexes out of use, and makes them again when no other program uses the database.

use std::time::Duration;

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::{error, warn};

use crate::{error::sqlite_message, hermes_format::LOG, schema::meta};

use super::{
    DEFERRAL, Place, STALE, SUBSTRINGS, SearchIndex, WORDS, drop_triggers,
    form::{Form, delete_notes, delete_rebuild_notes},
    lock_rebuild,
};

impl SearchIndex {
    /// Writes down that the indexes have a gap from now on, and stops their triggers. Both happen, or nothing.
    pub(crate) fn leave_out(conn: &Connection) -> rusqlite::Result<()> {
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        meta::set(&tx, STALE, "1")?;
        drop_triggers(&tx)?;
        tx.commit()
    }

    /// The same for this store, after [`leave_out`](Self::leave_out) did it for the file.
    pub(crate) fn mark_out_of_use(&mut self, reason: &rusqlite::Error) {
        self.is_in_use = false;
        error!(
            target: LOG,
            "state.db FTS indexes remain corrupt ({}); disabled FTS sync and retrying the canonical write. Search \
             temporarily uses LIKE until a later SessionDB open rebuilds the indexes.",
            sqlite_message(reason),
        );
    }

    /// Tries the repair again, if it is time for it. Returns `true` if the indexes are in use again now.
    pub(crate) fn retry(&mut self, conn: &Connection, place: Place<'_>, is_safe: bool) -> bool {
        if self.is_in_use {
            return false;
        }
        if !is_safe {
            self.retries.forget_pauses();
            return false;
        }
        if !self.retries.is_due(place) {
            return false;
        }
        let recovered =
            Form::of(conn).and_then(|form| self.recover(conn, place, form, Duration::ZERO));
        recovered.unwrap_or_else(|error| {
            warn!(
                target: LOG,
                "In-process retry of the deferred stale state.db FTS rebuild failed; will retry later.\n{}",
                sqlite_message(&error),
            );
            false
        })
    }

    /// Makes the indexes again, if no other program uses the database. Otherwise they stay out of use.
    pub(super) fn recover(
        &mut self,
        conn: &Connection,
        place: Place<'_>,
        form: Form,
        wait: Duration,
    ) -> rusqlite::Result<bool> {
        if self.retries.is_stopped(conn, place)? {
            return Ok(false);
        }
        let Some(_lock) = lock_rebuild(place.database, wait) else {
            warn!(
                target: LOG,
                "Deferred stale state.db FTS rebuild: another process holds the rebuild authority; canonical writes and \
                 LIKE search remain available.",
            );
            return Ok(false);
        };
        let has_substrings = form == Form::Current || !is_missing(conn, SUBSTRINGS);
        if let Err(error) = make_again(conn, form, has_substrings) {
            // Also a file in which the change stopped in the middle must not use the old indexes.
            drop_triggers(conn)?;
            error!(
                target: LOG,
                "Automatic rebuild of stale FTS indexes failed ({}); canonical writes remain enabled with FTS detached.",
                sqlite_message(&error),
            );
            return Ok(false);
        }
        self.is_in_use = true;
        self.retries.start_pauses_again();
        warn!(
            target: LOG,
            "Rebuilt stale state.db FTS indexes from canonical messages and restored sync triggers.",
        );
        Ok(true)
    }
}

/// One transaction, so that no message is saved between the new indexes and their triggers.
fn make_again(conn: &Connection, form: Form, has_substrings: bool) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    for trigger in [super::WORD_TRIGGERS, super::SUBSTRING_TRIGGERS].as_flattened() {
        tx.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}"))?;
    }
    if has_substrings {
        tx.execute_batch("DROP TABLE IF EXISTS messages_fts_trigram")?;
    }
    tx.execute_batch(
        "DROP VIEW IF EXISTS messages_fts_trigram_src; DROP TABLE IF EXISTS messages_fts;",
    )?;
    tx.execute_batch(form.words())?;
    if has_substrings {
        tx.execute_batch(form.substrings())?;
    }
    tx.execute_batch(&form.fill(WORDS))?;
    if has_substrings {
        tx.execute_batch(&form.fill(SUBSTRINGS))?;
    }
    if form == Form::Current {
        tx.execute_batch(&delete_rebuild_notes())?;
    }
    tx.execute_batch(&delete_notes(&[STALE, DEFERRAL]))?;
    tx.commit()
}

/// A damaged index gives another error, and it is not missing.
fn is_missing(conn: &Connection, table: &str) -> bool {
    conn.prepare(&format!("SELECT * FROM {table} LIMIT 0"))
        .is_err_and(|error| {
            sqlite_message(&error)
                .to_lowercase()
                .contains("no such table")
        })
}
