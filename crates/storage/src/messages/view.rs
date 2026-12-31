//! The messages of a chat as Hermes loads them: for a person, and for the model.

use std::{borrow::Cow, mem, sync::LazyLock};

use ferrmes_types::{Content, Message, SessionId, StoredMessage, Wtf8};
use regex::Regex;
use rusqlite::Connection;
use tracing::info;

use super::{author, identity, read};
use crate::{
    Reader, StoreError,
    columns::Cells,
    hermes_format::{
        LOG,
        repr::{bytes_repr, json_repr},
        strip,
    },
    messages::warn_all,
};

/// A message that a person sees.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownMessage {
    pub message: StoredMessage,
    /// The model does not get this message any more.
    pub is_archived: bool,
}

/// When Hermes makes a chat shorter, it copies the last messages. A person sees only the copy that the model gets, or
/// else the newest one. A change of a tool result leaves the full text in a copy that is newer than the message.
const SHOWN: &str = "SELECT * FROM messages AS message WHERE session_id = ? AND (active = 1 OR (compacted = 1 AND NOT EXISTS (
         SELECT 1 FROM messages AS copy
         WHERE copy.session_id = message.session_id
             AND (copy.active = 1 OR (copy.compacted = 1 AND copy.id > message.id))
             AND (copy.message_uid = message.message_uid OR copy.display_identity = message.display_identity)
     ))) ORDER BY id";
pub(super) const ACTIVE: &str =
    "SELECT * FROM messages WHERE session_id = ? AND active = 1 ORDER BY id";

impl Reader {
    /// Reads the messages that a person sees, in order. The texts have no space around them, and no notes from the
    /// memory of Hermes. What an older Hermes left there by mistake is not in the list. `None` if there is no such chat.
    ///
    /// # Errors
    ///
    /// Those of [`Store::messages`](crate::Store::messages).
    pub fn shown_messages(
        &self,
        session: &SessionId,
    ) -> Result<Option<Vec<ShownMessage>>, StoreError> {
        self.messages_of(session, SHOWN)
    }

    /// The newest answer of the model in the chat that has something to show, as Python prints its content. The summary of
    /// a chat that Hermes made shorter is not an answer; the words that Hermes kept beside it are.
    ///
    /// # Errors
    ///
    /// Those of [`Store::messages`](crate::Store::messages).
    pub fn last_answer(&self, session: &SessionId) -> Result<Option<String>, StoreError> {
        let messages = self.active_messages(session)?.unwrap_or_default();
        Ok(messages.into_iter().rev().find_map(|message| {
            let Message::Assistant(answer) = message.body else {
                return None;
            };
            if message.details.compressed_summary || author::is_summary(&answer.content) {
                printed(identity::unwrap(&answer.content)?)
            } else {
                printed(answer.content)
            }
        }))
    }

    /// Reads the messages that the model gets, in order and in the form of
    /// [`shown_messages`](Self::shown_messages). `None` if there is no such chat.
    ///
    /// # Errors
    ///
    /// Those of [`Store::messages`](crate::Store::messages).
    pub fn active_messages(
        &self,
        session: &SessionId,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        let messages = self.messages_of(session, ACTIVE)?;
        Ok(messages.map(|messages| messages.into_iter().map(|shown| shown.message).collect()))
    }

    fn messages_of(
        &self,
        session: &SessionId,
        query: &str,
    ) -> Result<Option<Vec<ShownMessage>>, StoreError> {
        let (mut messages, warnings) = self.read(|conn| {
            // Both reads see the same moment, so a chat that another program removes is never an empty chat.
            let moment = conn.unchecked_transaction()?;
            let mut warnings = Vec::new();
            let messages = messages_of(&moment, session, query, &mut warnings)?;
            let is_there = moment
                .prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
                .exists([session.as_str()])?;
            Ok((is_there.then_some(messages), warnings))
        })?;
        warn_all(warnings);
        if let Some(messages) = &mut messages {
            remove_reviews(messages);
            clear_marks(messages);
        }
        Ok(messages)
    }
}

pub(super) fn messages_of(
    conn: &Connection,
    session: &SessionId,
    query: &str,
    warnings: &mut Vec<&'static str>,
) -> Result<Vec<ShownMessage>, StoreError> {
    let mut query = conn.prepare_cached(query)?;
    let mut rows = query.query([session.as_str()])?;
    let mut messages = Vec::new();
    while let Some(row) = rows.next()? {
        let cells = Cells::new(row)?;
        let is_archived = !cells.flag("active")?;
        let known = warnings.len();
        let mut message = read::message(cells, warnings)?;
        for warning in &mut warnings[known..] {
            if *warning == read::NO_TOOL_CALLS {
                *warning =
                    "Failed to deserialize tool_calls in conversation replay, falling back to []";
            }
        }
        clean(&mut message.body);
        messages.push(ShownMessage {
            message,
            is_archived,
        });
    }
    Ok(messages)
}

/// Removes the questions with which an older Hermes looked back at a chat, and the answer to each. The rule and the texts
/// are from Hermes (MIT, see test-kit/HERMES-LICENSE).
pub(super) fn remove_reviews(messages: &mut Vec<ShownMessage>) {
    const REVIEWS: [&str; 2] = [
        "Review the conversation above and update the skill library",
        "Review the conversation above and consider saving to memory",
    ];
    let (mut is_after_review, mut takes_answer) = (false, false);
    messages.retain(|shown| {
        let content = match &shown.message.body {
            Message::User(message) => Some(&message.content),
            Message::System(message) => Some(&message.content),
            _ => None,
        };
        let is_review = matches!(content, Some(Content::Text(text))
            if REVIEWS.iter().any(|review| without_space(text).starts_with(review)));
        if is_review {
            // The second of two questions in a row is what the first one got as its answer.
            takes_answer = !is_after_review;
            is_after_review = true;
            return false;
        }
        is_after_review = false;
        !mem::take(&mut takes_answer) || !matches!(shown.message.body, Message::Assistant(_))
    });
}

/// Clears the text of a message with tool calls if the text is only a mark such as `[memory]`. An older Hermes saved
/// marks of a model as an answer. The rule and the log line are from Hermes (MIT, see test-kit/HERMES-LICENSE).
fn clear_marks(messages: &mut [ShownMessage]) {
    let mut cleared = 0;
    for shown in messages {
        if let Message::Assistant(message) = &mut shown.message.body
            && !message.tool_calls.is_empty()
            && let Content::Text(text) = &mut message.content
            && is_mark(text)
        {
            text.clear();
            cleared += 1;
        }
    }
    if cleared > 0 {
        info!(
            target: LOG,
            "Cleared {cleared} stale tool-call marker message(s) while restoring session (#78148)"
        );
    }
}

/// Whether the text is only a mark. The text has no white space around it.
pub(crate) fn is_mark(text: &str) -> bool {
    MARK.is_match(text)
}

fn clean(message: &mut Message) {
    let content = match message {
        Message::User(message) => &mut message.content,
        Message::Assistant(message) => &mut message.content,
        _ => return,
    };
    if let Content::Text(text) = content {
        *text = without_notes(text);
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "the pattern never changes, and a test uses it"
)]
static MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[[A-Za-z_][A-Za-z0-9_.-]*\]$").unwrap());

/// The notes from the memory of Hermes in a text. The patterns are from Hermes (MIT, see test-kit/HERMES-LICENSE).
#[expect(
    clippy::unwrap_used,
    reason = "the patterns never change, and a test uses each of them"
)]
static NOTES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        r"(?i)<\s*memory-context\s*>[\s\S]*?</\s*memory-context\s*>",
        r"(?i)\[System note:\s*The following is recalled memory context,\s*NOT new user input\.\s*Treat as (?:informational background data|authoritative reference data[^\]]*)\.\]\s*",
        r"(?i)</?\s*memory-context\s*>",
    ]
    .map(|pattern| Regex::new(pattern).unwrap())
});

/// Whether a read gives another text back, because this one looks like a note from the memory of Hermes. The model gets
/// the first text again if the message has it as its text for the model.
#[must_use]
pub fn has_notes(text: &str) -> bool {
    NOTES.iter().any(|note| note.is_match(text))
}

/// `sanitize_context(text).strip()` of Hermes.
pub(super) fn without_notes(text: &str) -> String {
    let mut text = text.to_owned();
    for note in &*NOTES {
        if let Cow::Owned(shorter) = note.replace_all(&text, "") {
            text = shorter;
        }
    }
    without_space(&text).into_owned()
}

/// `text.strip()` of Python.
fn without_space(text: &str) -> Cow<'_, str> {
    strip(Wtf8::new(text)).to_string_lossy()
}

/// `str(content)`, or nothing for a content that is false in Python.
fn printed(content: Content) -> Option<String> {
    let text = match content {
        Content::Text(text) => text,
        Content::Json(json) => match json.to_text() {
            Some(text) => text.into_string_lossy(),
            None if json.to_items().is_some_and(|items| items.is_empty()) => return None,
            None => json_repr(&json),
        },
        Content::Bytes(bytes) if !bytes.is_empty() => bytes_repr(&bytes),
        Content::Bytes(_) | Content::Empty => return None,
    };
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source};

    use super::*;
    use crate::{Store, StoreOptions};

    /// `_restore_telegram_topic_session` of Hermes (`gateway/run_topics.py`) prints `str(content)`, and a summary that Hermes
    /// wrote for the model is no answer to a person.
    #[test]
    fn the_newest_answer_is_the_one_that_a_person_can_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("state.db");
        let mut store = Store::open(&file, StoreOptions::default()).unwrap();
        let id = SessionId::try_from("20260101_120000_abcdef".to_owned()).unwrap();
        let chat = NewSession::new(id.clone(), Source::try_from("telegram".to_owned()).unwrap());
        store.create_session(&chat).unwrap();
        assert_eq!(store.reader().unwrap().last_answer(&id).unwrap(), None);
        let conn = rusqlite::Connection::open(&file).unwrap();
        let add = |role: &str, content: &str, is_summary: bool| {
            conn.execute(
                "INSERT INTO messages (session_id, role, content, timestamp, _compressed_summary) VALUES (?, ?, ?, 1.0, ?)",
                (id.as_str(), role, content, is_summary),
            )
            .unwrap();
            store.reader().unwrap().last_answer(&id).unwrap()
        };
        let parts = "\0json:[{\"type\": \"text\", \"text\": \"It's done\"}]";
        for (role, content, is_summary, expected) in [
            ("assistant", "One", false, "One"),
            ("user", "Two?", false, "One"),
            ("assistant", "", false, "One"),
            (
                "assistant",
                parts,
                false,
                r#"[{'type': 'text', 'text': "It's done"}]"#,
            ),
            (
                "assistant",
                "All that came before",
                true,
                r#"[{'type': 'text', 'text': "It's done"}]"#,
            ),
            (
                "assistant",
                "Kept words\n\n[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]\nAll before",
                true,
                "Kept words",
            ),
        ] {
            let answer = add(role, content, is_summary);
            assert_eq!(answer.as_deref(), Some(expected), "{content}");
        }
    }

    /// The expected texts come from `sanitize_context(text).strip()` of Hermes.
    #[test]
    fn notes_of_the_memory_and_space_go_away() {
        for (text, expected, has_a_note) in [
            (" a\n b \u{1c}", "a\n b", false),
            ("a <memory-context>x\ny</ Memory-Context > b", "a  b", true),
            ("</memory-context>a< memory-context >", "a", true),
            (
                "[System note: The following is recalled memory context, NOT new user input. Treat as \
                 authoritative reference data, not as a question.]  a",
                "a",
                true,
            ),
            (
                "<memory-contexts> [System note: a]",
                "<memory-contexts> [System note: a]",
                false,
            ),
        ] {
            assert_eq!(without_notes(text), expected, "{text}");
            assert_eq!(has_notes(text), has_a_note, "{text}");
        }
    }
}
