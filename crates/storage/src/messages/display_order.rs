//! Gives the messages of an older file their place in the list that a person sees.

use std::collections::{HashMap, HashSet, hash_map::Entry};

use ferrmes_types::SessionId;
use rusqlite::{Connection, Transaction, named_params};

use super::{
    author::STEER,
    cells::Row,
    generations::{fold, has_restated_uid},
    pages::parts,
    warn_all,
};
use crate::{Reader, Store, StoreError};

/// How many rows are in memory at a time.
const ROWS: i64 = 1000;

fn lacks_place(conn: &Connection, session: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM messages WHERE session_id = ? AND (active = 1 OR compacted = 1)
             AND (display_order IS NULL OR display_identity IS NULL) LIMIT 1",
    )?
    .exists([session])
}

impl Reader {
    /// Whether an older version wrote messages of the chat, so that [`Store::order_messages`] has to run before a
    /// [page](Self::message_page) for a person. A chat with older parts needs no order.
    ///
    /// # Errors
    ///
    /// If the file is not readable.
    pub fn lacks_order(&self, session: &SessionId) -> Result<bool, StoreError> {
        self.read(|conn| {
            let is_whole = parts(conn, session)?.len() == 1;
            Ok(is_whole && lacks_place(conn, session.as_str())?)
        })
    }
}

impl Store {
    /// Gives each message of the chat its place in the list, if one has none.
    ///
    /// # Errors
    ///
    /// If the file is not writable, or if a message is damaged.
    pub fn order_messages(&mut self, session: &SessionId) -> Result<(), StoreError> {
        let warnings = self.write(|tx| {
            let mut warnings = Vec::new();
            if lacks_place(tx, session.as_str())? {
                order(tx, session.as_str(), &mut warnings)?;
            }
            Ok(warnings)
        })?;
        warn_all(warnings);
        Ok(())
    }
}

/// The rules are those of `_reconcile_display_orders` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).
fn order(
    tx: &Transaction<'_>,
    session: &str,
    warnings: &mut Vec<&'static str>,
) -> Result<(), StoreError> {
    let more_than_once = tx
        .prepare_cached(
            "SELECT message_uid FROM messages WHERE session_id = ? AND active = 1 AND message_uid IS NOT NULL
             GROUP BY message_uid HAVING COUNT(*) > 1",
        )?
        .query_map([session], |row| row.get::<_, String>(0))?
        .collect::<Result<HashSet<_>, _>>()?;
    let select = format!(
        "SELECT id, role, content, timestamp, tool_call_id, tool_calls, tool_name, api_content, display_kind,
             display_metadata, display_order, display_identity, message_uid, absorbed_message_uids, _compressed_summary,
             active, compacted
         FROM messages INDEXED BY idx_messages_session_id
         WHERE session_id = :session AND id > :after AND (active = 1 OR compacted = 1 OR display_kind = '{STEER}')
         ORDER BY id LIMIT {ROWS}"
    );
    let mut update = tx.prepare_cached(
        "UPDATE messages SET display_order = ?, display_identity = ? WHERE id = ?",
    )?;
    let mut first_of_identity: HashMap<Vec<u8>, i64> = HashMap::new();
    let mut identity_of_uid: HashMap<String, Vec<u8>> = HashMap::new();
    let mut place_of_uid: HashMap<(String, Vec<u8>), i64> = HashMap::new();
    let mut owners: HashMap<i64, String> = HashMap::new();
    let mut last = 0;
    loop {
        let rows = Row::all(
            tx,
            &select,
            named_params! { ":session": session, ":after": last },
        )?;
        let Some(end) = rows.last() else {
            return Ok(());
        };
        last = end.id();
        let mut changes = Vec::new();
        for row in &rows {
            let (id, known) = (row.id(), row.integer("display_order"));
            let identity = row.identity(warnings)?;
            let is_stored = |identity: &[u8]| {
                row.cell("display_identity")
                    .as_bytes_or_null()
                    .ok()
                    .flatten()
                    == Some(identity)
            };
            if !row.is("active") && !row.is("compacted") {
                if !is_stored(&identity) {
                    changes.push((known, identity, id));
                }
                continue;
            }
            let identity = fold(row, identity, &mut identity_of_uid, warnings)?;
            if !row.is("active") && known.unwrap_or_default() > id {
                continue;
            }
            let kept = known.filter(|_| is_stored(&identity)).unwrap_or(id);
            let mut order = *first_of_identity.entry(identity.clone()).or_insert(kept);
            let uid = row.filled("message_uid");
            // Two messages of one moment can have one identity. A message with a uid never takes the place of another.
            if let Some(uid) = uid {
                let is_of_other = owners.get(&order).is_some_and(|owner| owner != uid);
                if is_of_other && !has_restated_uid(row, warnings)? {
                    order = id;
                }
                order = *place_of_uid
                    .entry((uid.to_owned(), identity.clone()))
                    .or_insert(order);
                if let Entry::Vacant(free) = owners.entry(order) {
                    free.insert(uid.to_owned());
                }
            }
            if uid.is_none_or(|uid| row.is("active") && more_than_once.contains(uid)) {
                order = id;
            }
            if known != Some(order) || !is_stored(&identity) {
                changes.push((Some(order), identity, id));
            }
        }
        for (order, identity, id) in changes {
            update.execute((order, identity, id))?;
        }
    }
}
