//! What a person decides about a chat in the list: whether it is in the archive, on top, hidden, or read. All parts of a
//! chat that got shorter have the same flags, because a list finds a chat by its first part.
//!
//! The statements are from `persistence/sqlite/conversation/_store/sessions.py` and `titles.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use ferrmes_types::{SessionId, Timestamp};
use rusqlite::{OptionalExtension as _, Transaction, types::Value};

use super::{
    compression::tip,
    titles::{BOT_CHAT, RECOVERABLE, is_recoverable},
};
use crate::{Store, StoreError, schema::marks};

impl Store {
    /// Puts a chat into the archive, or takes it out again. The chat of a bot loses its name there, so the bot can start a
    /// new one.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_archived(&mut self, session: &SessionId, on: bool) -> Result<(), StoreError> {
        self.write(|tx| {
            set(tx, session, "archived = ?, auto_archived = 0", on.into())?;
            if on {
                release_bot_chat(tx, session)?;
            }
            Ok(())
        })
    }

    /// Takes a chat out of the archive if it got there by an accident: its program ended. Returns whether it did.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn bring_back_from_archive(&mut self, session: &SessionId) -> Result<bool, StoreError> {
        self.write(|tx| {
            let is_archived = tx
                .prepare_cached("SELECT COALESCE(archived, 0) != 0 FROM sessions WHERE id = ?")?
                .query_row([session.as_str()], |row| row.get(0))
                .optional()?;
            if is_archived != Some(true) || !is_recoverable(tx, session.as_str())? {
                return Ok(false);
            }
            set(tx, session, "archived = ?, auto_archived = 0", false.into())?;
            // With this end, the chat would also come back after a person put it into the archive.
            tx.prepare_cached(
                "UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?",
            )?
            .execute([tip(tx, session)?.as_str()])?;
            Ok(true)
        })
    }

    /// The same for the chat of the bot, which has its own title.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn bring_back_bot_chat(&mut self) -> Result<bool, StoreError> {
        let chat = self.read(|conn| {
            Ok(conn
                .prepare_cached("SELECT id FROM sessions WHERE title = ?")?
                .query_row([BOT_CHAT], |row| row.get::<_, String>(0))
                .optional()?)
        })?;
        match chat.and_then(|chat| SessionId::new(chat).ok()) {
            Some(chat) => self.bring_back_from_archive(&chat),
            None => Ok(false),
        }
    }

    /// Puts a chat on top of the list. Then it is not hidden any more, except the chat of a bot.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_pinned(&mut self, session: &SessionId, on: bool) -> Result<(), StoreError> {
        self.write(|tx| {
            set(tx, session, "pinned = ?", on.into())?;
            let is_of_the_bot = tx
                .prepare_cached(
                    "SELECT 1 FROM sessions WHERE id = ? AND hidden != 0 AND title = ?",
                )?
                .exists([session.as_str(), BOT_CHAT])?;
            if on && !is_of_the_bot {
                set(tx, session, "hidden = ?", false.into())?;
            }
            Ok(())
        })
    }

    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_hidden(&mut self, session: &SessionId, on: bool) -> Result<(), StoreError> {
        self.write(|tx| set(tx, session, "hidden = ?", on.into()))
    }

    /// Notes that a person read the chat until now, or that they did not.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_read(&mut self, session: &SessionId, is_read: bool) -> Result<(), StoreError> {
        let until = if is_read {
            Timestamp::now().as_secs_f64()
        } else {
            0.0
        };
        self.write(|tx| set(tx, session, "last_read_at = ?", until.into()))
    }
}

/// Changes all parts of a chat.
fn set(
    tx: &Transaction<'_>,
    session: &SessionId,
    change: &str,
    value: Value,
) -> Result<(), StoreError> {
    let sql = format!(
        "{} UPDATE sessions SET {change} WHERE id IN (SELECT id FROM lineage)",
        lineage()
    );
    let id = session.as_str().to_owned();
    tx.prepare_cached(&sql)?
        .execute([Value::from(id.clone()), id.into(), value])?;
    Ok(())
}

/// `lineage`: all parts of a chat that got shorter. The statement needs the id of any part two times.
fn lineage() -> String {
    let is_next_part = marks::is_next_part("child", "parent");
    format!(
        "WITH RECURSIVE
             ancestors(id) AS (
                 SELECT ?
                 UNION
                 SELECT parent.id FROM ancestors a
                 JOIN sessions child ON child.id = a.id
                 JOIN sessions parent ON parent.id = child.parent_session_id
                 WHERE parent.end_reason = 'compression' AND {is_next_part}
             ),
             descendants(id) AS (
                 SELECT ?
                 UNION
                 SELECT child.id FROM descendants d
                 JOIN sessions parent ON parent.id = d.id
                 JOIN sessions child ON child.parent_session_id = parent.id
                 WHERE parent.end_reason = 'compression' AND {is_next_part}
             ),
             lineage(id) AS (SELECT id FROM ancestors UNION SELECT id FROM descendants)"
    )
}

/// The chat of a bot becomes a normal chat in the archive. Its end must not bring it back.
fn release_bot_chat(tx: &Transaction<'_>, session: &SessionId) -> Result<(), StoreError> {
    let (lineage, id) = (lineage(), session.as_str());
    let has_name = tx
        .prepare_cached(&format!(
            "{lineage} SELECT 1 FROM sessions WHERE id IN (SELECT id FROM lineage) AND title = ?"
        ))?
        .exists([id, id, BOT_CHAT])?;
    if !has_name {
        return Ok(());
    }
    let ends = RECOVERABLE.map(|end| format!("'{end}'")).join(", ");
    tx.prepare_cached(&format!(
        "{lineage} UPDATE sessions
         SET end_reason = CASE WHEN end_reason IN ({ends}) THEN NULL ELSE end_reason END, hidden = 0,
             title_source = CASE WHEN title = ? THEN NULL ELSE title_source END, title = NULLIF(title, ?)
         WHERE id IN (SELECT id FROM lineage)"
    ))?
    .execute([id, id, BOT_CHAT, BOT_CHAT])?;
    Ok(())
}
