//! The title of a chat. A person gives it, or a model, or it is the start of the first question.
//!
//! The rules and the texts are those of `persistence/sqlite/conversation/_store/titles.py` and `_schema.py` of Hermes
//! (MIT, see test-kit/HERMES-LICENSE).

use std::sync::LazyLock;

use ferrmes_types::SessionId;
use regex::Regex;
use rusqlite::{OptionalExtension as _, Transaction};

use super::{compression::tip, leases::earlier_parts};
use crate::{
    Reader, Store, StoreError,
    schema::{marks, next_title},
};

const LONGEST: usize = 100;
/// The chat of a bot. Hermes finds it by its name.
/// The title of the chat that other bots and programs use to reach the bot.
pub const BOT_CHAT: &str = "Bot Chat";
/// After these ends, Hermes can open the chat again.
pub(super) const RECOVERABLE: [&str; 4] = [
    "agent_close",
    "ws_orphan_reap",
    "superseded_by_resume",
    "startup_orphan_reap",
];

/// Who gave a chat its title, from the weakest to the strongest. Only a stronger one takes the place of a title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TitleSource {
    /// It is a part of the first question.
    Question,
    Model,
    Person,
}

impl TitleSource {
    const ALL: [Self; 3] = [Self::Question, Self::Model, Self::Person];

    /// The name in the file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Question => "derived",
            Self::Model => "llm",
            Self::Person => "user",
        }
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.name() == name)
    }
}

/// The title of a chat, as the file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedTitle {
    pub text: String,
    /// `None` in a chat of an older program, or for a name that nobody knows.
    pub source: Option<TitleSource>,
}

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

    /// The title for a chat that goes on from one with this title: it gets a number.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn next_title(&self, title: &str) -> Result<String, StoreError> {
        self.read(|conn| Ok(next_title(conn, title)?))
    }

    /// The same, with the one who gave the title.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn saved_title(&self, session: &SessionId) -> Result<Option<SavedTitle>, StoreError> {
        self.read(|conn| {
            let title = conn
                .prepare_cached(
                    "SELECT title, title_source FROM sessions WHERE id = ? AND title IS NOT NULL",
                )?
                .query_row([session.as_str()], |row| {
                    let source: Option<String> = row.get(1)?;
                    Ok(SavedTitle {
                        text: row.get(0)?,
                        source: source.as_deref().and_then(TitleSource::named),
                    })
                });
            Ok(title.optional()?)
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
            let Some(now) = Now::of(tx, session)? else {
                return Ok(false);
            };
            if now.is_of_the_bot && title != BOT_CHAT {
                refusal = Some(TitleError::OfTheBot);
                return Ok(false);
            }
            if let Some(holder) = free(tx, session, title)? {
                let title = title.to_owned();
                refusal = Some(TitleError::Taken { title, holder });
                return Ok(false);
            }
            set(tx, session, title, TitleSource::Person)?;
            Ok(true)
        })?;
        refusal.map_or(Ok(is_set), Err)
    }

    /// Takes the title away from a chat. Returns false if there is no such chat.
    ///
    /// # Errors
    ///
    /// If it is the chat of a bot, or if the file does not work.
    pub fn clear_title(&mut self, session: &SessionId) -> Result<bool, TitleError> {
        let now = self.write(|tx| {
            let now = Now::of(tx, session)?;
            if now.as_ref().is_some_and(|now| !now.is_of_the_bot) {
                tx.prepare_cached(
                    "UPDATE sessions SET title = NULL, title_source = NULL WHERE id = ?",
                )?
                .execute([session.as_str()])?;
            }
            Ok(now)
        })?;
        match now {
            Some(now) if now.is_of_the_bot => Err(TitleError::OfTheBot),
            now => Ok(now.is_some()),
        }
    }

    /// Gives a chat a title that no person wrote. Returns the title that the chat has now, or `None` if it keeps
    /// another one or if there is no such chat. With `can_count`, a title that another chat has gets a number.
    ///
    /// # Errors
    ///
    /// If another chat has the title, if it is too long, or if the file does not work.
    pub fn set_auto_title(
        &mut self,
        session: &SessionId,
        title: &str,
        source: TitleSource,
        can_count: bool,
    ) -> Result<Option<String>, TitleError> {
        let Some(title) = clean_title(title)? else {
            return Ok(None);
        };
        let mut refusal = None;
        let given = self.write(|tx| {
            let now = Now::of(tx, session)?.filter(|now| {
                !(now.is_of_the_bot && title != BOT_CHAT)
                    && now.authority.is_none_or(|authority| authority < source)
            });
            if now.is_none() {
                return Ok(None);
            }
            let mut title = title.clone();
            let mut holder = free(tx, session, &title)?;
            if holder.is_some() && can_count {
                title = next_title(tx, &title)?;
                holder = free(tx, session, &title)?;
            }
            if let Some(holder) = holder {
                refusal = Some(TitleError::Taken { title, holder });
                return Ok(None);
            }
            set(tx, session, &title, source)?;
            Ok(Some(title))
        })?;
        refusal.map_or(Ok(given), Err)
    }
}

/// What a chat has before it gets a title.
struct Now {
    is_of_the_bot: bool,
    /// `None`: the chat has no title.
    authority: Option<TitleSource>,
}

impl Now {
    /// `None`: there is no such chat.
    fn of(tx: &Transaction<'_>, session: &SessionId) -> Result<Option<Self>, StoreError> {
        let now = tx
            .prepare_cached(
                "SELECT title, title_source, COALESCE(hidden, 0) FROM sessions WHERE id = ?",
            )?
            .query_row([session.as_str()], |row| {
                let (title, source) = (row.get::<_, Option<String>>(0)?, row.get(1)?);
                Ok(Self {
                    is_of_the_bot: title.as_deref() == Some(BOT_CHAT) && row.get(2)?,
                    authority: title.map(|_| authority(source)),
                })
            });
        Ok(now.optional()?)
    }
}

/// An older program wrote no source. Then a person can have given the title.
fn authority(source: Option<String>) -> TitleSource {
    source.map_or(TitleSource::Person, |source| {
        TitleSource::named(&source).unwrap_or(TitleSource::Question)
    })
}

fn set(
    tx: &Transaction<'_>,
    session: &SessionId,
    title: &str,
    source: TitleSource,
) -> Result<(), StoreError> {
    tx.prepare_cached("UPDATE sessions SET title = ?, title_source = ? WHERE id = ?")?
        .execute((title, source.name(), session.as_str()))?;
    Ok(())
}

/// Takes the title away from a chat that needs it no more. Returns the chat that keeps it.
pub(super) fn free(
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
    if earlier_parts(tx, session.as_str())?.contains(&holder) {
        tx.prepare_cached("UPDATE sessions SET title = NULL WHERE id = ?")?
            .execute([&holder])?;
        return Ok(None);
    }
    let is_free =
        is_empty || title == BOT_CHAT && is_archived_by_hand && !is_recoverable(tx, &holder)?;
    if !is_free {
        return Ok(Some(holder));
    }
    tx.prepare_cached("UPDATE sessions SET title = NULL, title_source = NULL WHERE id = ?")?
        .execute([&holder])?;
    Ok(None)
}

pub(super) fn is_recoverable(tx: &Transaction<'_>, chat: &str) -> Result<bool, StoreError> {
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
        let [first, second] = chats(&mut store, ["first", "second"]);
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

    /// Intent: a chat that goes on after a compression takes the title of its earlier part, and leaves the rows as Hermes
    /// v1.0.8 does. An empty chat that ended also loses who gave the title.
    #[test]
    fn a_chat_takes_the_title_of_its_earlier_part() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let [first, empty, next] = chats(&mut store, ["first", "empty", "next"]);
        store.set_title(&first, "proj").unwrap();
        store.set_title(&empty, "ghost").unwrap();
        let other = Connection::open(&path).unwrap();
        other
            .execute_batch(
                "UPDATE sessions SET ended_at = 5 WHERE id != 'next';
                 UPDATE sessions SET end_reason = 'compression' WHERE id = 'first';
                 UPDATE sessions SET parent_session_id = 'first' WHERE id = 'next';",
            )
            .unwrap();
        let row = |id: &str| -> (Option<String>, Option<String>) {
            let read = "SELECT title, title_source FROM sessions WHERE id = ?";
            let row = other.query_row(read, [id], |row| Ok((row.get(0)?, row.get(1)?)));
            row.unwrap()
        };
        let person = || Some("user".to_owned());
        assert!(store.set_title(&next, "proj").unwrap());
        assert_eq!(row("first"), (None, person()));
        assert_eq!(row("next"), (Some("proj".to_owned()), person()));
        assert!(store.set_title(&next, "ghost").unwrap());
        assert_eq!(row("empty"), (None, None));
    }

    fn chats<const COUNT: usize>(store: &mut Store, names: [&str; COUNT]) -> [SessionId; COUNT] {
        names.map(|name| {
            let id = SessionId::new(name).unwrap();
            let chat = NewSession::new(id.clone(), Source::new("telegram").unwrap());
            store.create_session(&chat).unwrap();
            id
        })
    }

    fn saved(text: &str, source: TitleSource) -> SavedTitle {
        SavedTitle {
            text: text.to_owned(),
            source: Some(source),
        }
    }

    /// The titles that chats get by themselves, as in `tests/contracts/conversation/test_sessions_contract.py` of
    /// Hermes v1.0.8: only a better one takes the place of a title.
    #[test]
    fn a_title_only_gives_way_to_a_better_one() {
        use TitleSource::{Model, Person, Question};
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let [chat] = chats(&mut store, ["chat"]);
        let title = |store: &Store| store.reader().unwrap().saved_title(&chat).unwrap();
        for (new, source, now) in [
            ("first words", Question, Some("first words")),
            ("other words", Question, None),
            ("by  a model", Model, Some("by a model")),
            ("by the model again", Model, None),
            ("words", Question, None),
        ] {
            let given = store.set_auto_title(&chat, new, source, true).unwrap();
            assert_eq!(given.as_deref(), now, "{new}");
        }
        assert_eq!(title(&store), Some(saved("by a model", Model)));
        assert!(store.set_title(&chat, "by a person").unwrap());
        let given = store.set_auto_title(&chat, "model", Model, true).unwrap();
        assert_eq!(given, None);
        assert_eq!(title(&store), Some(saved("by a person", Person)));

        // An older Hermes saved no giver, so the title can be the one of a person.
        let other = Connection::open(&path).unwrap();
        other
            .execute("UPDATE sessions SET title_source = NULL", [])
            .unwrap();
        let given = store.set_auto_title(&chat, "model", Model, true).unwrap();
        assert_eq!(given, None);
        assert_eq!(title(&store).unwrap().source, None);
    }

    /// The same contract: a title that another chat has gets the next number, if it may have one.
    #[test]
    fn a_title_of_another_chat_gets_a_number() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let [first, third, chat, last] = chats(&mut store, ["first", "third", "chat", "last"]);
        store.set_title(&first, "100% proj").unwrap();
        store.set_title(&third, "100% proj #3").unwrap();
        let source = TitleSource::Model;
        let refused = store.set_auto_title(&chat, "100% proj", source, false);
        let problem = refused.unwrap_err().to_string();
        assert_eq!(
            problem,
            "Title '100% proj' is already in use by session first"
        );
        assert_eq!(store.reader().unwrap().saved_title(&chat).unwrap(), None);
        let given = store.set_auto_title(&chat, "100% proj", source, true);
        assert_eq!(given.unwrap().as_deref(), Some("100% proj #4"));
        let given = store.set_auto_title(&last, "100% proj #3", source, true);
        assert_eq!(given.unwrap().as_deref(), Some("100% proj #5"));
    }

    /// `tests/persistence_sqlite/core/test_canonical_title_guard.py` of Hermes: the bot finds its own hidden chat by the
    /// title, so nobody can change it, whoever gave it.
    #[test]
    fn the_own_chat_of_the_bot_keeps_its_title() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        for (title, is_hidden, is_of_the_bot) in [
            ("Bot Chat", true, true),
            ("Bot Chat", false, false),
            ("Other", true, false),
        ] {
            let [chat] = chats(&mut store, [&*format!("{title} {is_hidden}")]);
            let start = || {
                let other = Connection::open(&path).unwrap();
                other
                    .execute("UPDATE sessions SET title = NULL", [])
                    .unwrap();
                other
                    .execute(
                        "UPDATE sessions SET title = ?, title_source = 'derived', hidden = ? WHERE id = ?",
                        (title, is_hidden, chat.as_str()),
                    )
                    .unwrap();
            };
            start();
            let given = store.set_auto_title(&chat, "New", TitleSource::Model, true);
            assert_eq!(given.unwrap().is_none(), is_of_the_bot, "{chat:?}");
            start();
            let given = store.set_auto_title(&chat, title, TitleSource::Model, true);
            assert_eq!(given.unwrap().as_deref(), Some(title), "{chat:?}");
            assert!(store.set_title(&chat, title).unwrap(), "{chat:?}");
            let refused = matches!(store.set_title(&chat, "New"), Err(TitleError::OfTheBot));
            assert_eq!(refused, is_of_the_bot, "{chat:?}");
        }
    }

    #[test]
    fn a_chat_that_is_not_there_gets_no_title() {
        let home = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(&home.path().join("state.db"), StoreOptions::default()).unwrap();
        let chat = SessionId::new("gone").unwrap();
        assert!(!store.set_title(&chat, "Trip").unwrap());
        let given = store.set_auto_title(&chat, "Trip", TitleSource::Model, true);
        assert_eq!(given.unwrap(), None);
    }
}
