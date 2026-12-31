//! The title that a person gives a chat.
//!
//! The rules and the texts are those of `persistence/sqlite/conversation/_store/titles.py` of Hermes (MIT, see
//! test-kit/HERMES-LICENSE).

use std::sync::LazyLock;

use ferrmes_types::SessionId;
use regex::Regex;
use rusqlite::{OptionalExtension as _, Transaction};

use super::{compression::tip, leases::earlier_parts};
use crate::{Reader, Store, StoreError, schema::marks};

const LONGEST: usize = 100;
/// The chat of a bot. Hermes finds it by its name.
const BOT_CHAT: &str = "Bot Chat";
/// After these ends, Hermes can open the chat again.
const RECOVERABLE: [&str; 4] = [
    "agent_close",
    "ws_orphan_reap",
    "superseded_by_resume",
    "startup_orphan_reap",
];

#[derive(Debug, thiserror::Error)]
pub enum TitleError {
    #[error("Title too long ({0} chars, max {LONGEST})")]
    TooLong(usize),
    #[error("Title '{title}' is already in use by session {holder}")]
    Taken { title: String, holder: String },
    #[error(
        "This is the bot's canonical Bot Chat — its name is its identity, and renaming it would orphan the conversation. To start fresh, create a new bot instead."
    )]
    OfTheBot,
    #[error("{0}")]
    Store(#[from] StoreError),
}

/// A title without signs that nobody sees. `None`: nothing is left.
///
/// # Errors
///
/// If the title is too long.
pub fn clean_title(title: &str) -> Result<Option<String>, TitleError> {
    static HIDDEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let signs = r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f\u{200b}-\u{200f}\u{2028}-\u{202e}\u{2060}-\u{2069}\u{feff}\u{fffc}\u{fff9}-\u{fffb}]";
        Regex::new(signs).ok()
    });
    let shown = HIDDEN
        .as_ref()
        .map_or_else(|| title.into(), |hidden| hidden.replace_all(title, ""));
    let words: Vec<_> = shown.split_whitespace().collect();
    let title = words.join(" ");
    match title.chars().count() {
        0 => Ok(None),
        count if count > LONGEST => Err(TitleError::TooLong(count)),
        _ => Ok(Some(title)),
    }
}

impl Reader {
    /// The title of a chat. `None` if it has none, or if there is no such chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn title(&self, session: &SessionId) -> Result<Option<String>, StoreError> {
        self.read(|conn| {
            let title = conn
                .prepare_cached("SELECT title FROM sessions WHERE id = ?")?
                .query_row([session.as_str()], |row| row.get(0))
                .optional()?;
            Ok(title.flatten())
        })
    }
}

impl Store {
    /// Gives a chat the title that a person wants. It must come from [`clean_title`]. Returns false if there is no such
    /// chat.
    ///
    /// # Errors
    ///
    /// If another chat has the title, or if the file does not work.
    pub fn set_title(&mut self, session: &SessionId, title: &str) -> Result<bool, TitleError> {
        let mut refusal = None;
        let is_set = self.write(|tx| {
            let now = tx
                .prepare_cached(
                    "SELECT COALESCE(title, ''), COALESCE(hidden, 0) FROM sessions WHERE id = ?",
                )?
                .query_row([session.as_str()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
                })
                .optional()?;
            let Some((old, is_hidden)) = now else {
                return Ok(false);
            };
            if old == BOT_CHAT && is_hidden && title != BOT_CHAT {
                refusal = Some(TitleError::OfTheBot);
                return Ok(false);
            }
            if let Some(holder) = free(tx, session, title)? {
                let title = title.to_owned();
                refusal = Some(TitleError::Taken { title, holder });
                return Ok(false);
            }
            let changed = tx
                .prepare_cached(
                    "UPDATE sessions SET title = ?, title_source = 'user' WHERE id = ?",
                )?
                .execute((title, session.as_str()))?;
            Ok(changed > 0)
        })?;
        refusal.map_or(Ok(is_set), Err)
    }
}

/// Takes the title away from a chat that needs it no more. Returns the chat that keeps it.
fn free(
    tx: &Transaction<'_>,
    session: &SessionId,
    title: &str,
) -> Result<Option<String>, StoreError> {
    let holder = tx
        .prepare_cached(&format!(
            "SELECT id, COALESCE(archived, 0) AND NOT COALESCE(auto_archived, 0),
                 message_count = 0 AND ended_at IS NOT NULL AND archived = 0 AND NOT COALESCE(hidden, 0)
                     AND NOT EXISTS (SELECT 1 FROM messages WHERE messages.session_id = sessions.id)
                     AND {} IS NOT 1
             FROM sessions WHERE title = ? AND id != ?",
            marks::mark("sessions", "_voice_chat"),
        ))?
        .query_row((title, session.as_str()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, bool>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })
        .optional()?;
    let Some((holder, is_archived_by_hand, is_empty)) = holder else {
        return Ok(None);
    };
    let is_free = is_empty
        || earlier_parts(tx, session.as_str())?.contains(&holder)
        || title == BOT_CHAT && is_archived_by_hand && !is_recoverable(tx, &holder)?;
    if !is_free {
        return Ok(Some(holder));
    }
    tx.prepare_cached("UPDATE sessions SET title = NULL, title_source = NULL WHERE id = ?")?
        .execute([&holder])?;
    Ok(None)
}

fn is_recoverable(tx: &Transaction<'_>, chat: &str) -> Result<bool, StoreError> {
    let last = match SessionId::new(chat) {
        Ok(chat) => tip(tx, &chat)?.to_string(),
        Err(_) => chat.to_owned(),
    };
    let reason: Option<String> = tx
        .prepare_cached("SELECT end_reason FROM sessions WHERE id = ?")?
        .query_row([last], |row| row.get(0))
        .optional()?
        .flatten();
    Ok(reason.is_some_and(|reason| RECOVERABLE.contains(&&*reason)))
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source, UserMessage};
    use rusqlite::Connection;

    use super::*;
    use crate::StoreOptions;

    /// `test_sanitize_title` cases of `tests/hermes_state/test_hermes_state.py` of Hermes.
    #[test]
    fn a_title_loses_the_signs_that_nobody_sees() {
        for (title, clean) in [
            ("  My   Project\t\nplan ", Some("My Project plan")),
            ("a\u{200b}b\u{202e}c\u{7}d", Some("abcd")),
            ("\u{feff}\u{200d} \u{1}", None),
            ("Проект 🚀", Some("Проект 🚀")),
        ] {
            assert_eq!(clean_title(title).unwrap().as_deref(), clean, "{title:?}");
        }
        assert_eq!(
            clean_title(&"é".repeat(100)).unwrap(),
            Some("é".repeat(100))
        );
        let error = clean_title(&"é".repeat(101)).unwrap_err();
        assert_eq!(error.to_string(), "Title too long (101 chars, max 100)");
    }

    /// The rules of `_resolve_title_conflict` of Hermes: a chat with messages keeps its title, and an empty one that
    /// ended gives it back.
    #[test]
    fn two_chats_never_have_the_same_title() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let [first, second] = ["first", "second"].map(|id| {
            let id = SessionId::new(id).unwrap();
            let chat = NewSession::new(id.clone(), Source::new("telegram").unwrap());
            store.create_session(&chat).unwrap();
            id
        });
        assert!(store.set_title(&first, "Trip").unwrap());
        let taken = store.set_title(&second, "Trip").unwrap_err();
        assert_eq!(
            taken.to_string(),
            "Title 'Trip' is already in use by session first"
        );
        assert_eq!(store.reader().unwrap().title(&second).unwrap(), None);

        let end = || {
            let other = Connection::open(&path).unwrap();
            other
                .execute("UPDATE sessions SET ended_at = 5 WHERE id = 'first'", [])
                .unwrap();
        };
        store
            .append(&first, &UserMessage::new("Hi").into())
            .unwrap();
        end();
        assert!(
            store.set_title(&second, "Trip").is_err(),
            "it has a message"
        );
        assert!(store.set_title(&second, "Other").unwrap());

        let third = SessionId::new("third").unwrap();
        let chat = NewSession::new(third.clone(), Source::new("telegram").unwrap());
        store.create_session(&chat).unwrap();
        let other = Connection::open(&path).unwrap();
        other
            .execute("UPDATE sessions SET ended_at = 5 WHERE id = 'third'", [])
            .unwrap();
        drop(other);
        assert!(store.set_title(&third, "Empty").unwrap());
        assert!(store.set_title(&second, "Empty").unwrap());
        let reader = store.reader().unwrap();
        assert_eq!(reader.title(&third).unwrap(), None);
        assert_eq!(reader.title(&second).unwrap().as_deref(), Some("Empty"));
    }

    #[test]
    fn a_chat_that_is_not_there_gets_no_title() {
        let home = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(&home.path().join("state.db"), StoreOptions::default()).unwrap();
        let chat = SessionId::new("gone").unwrap();
        assert!(!store.set_title(&chat, "Trip").unwrap());
    }
}
