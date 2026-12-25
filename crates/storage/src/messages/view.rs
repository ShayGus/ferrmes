//! The messages of a chat as Hermes loads them: for a person, and for the model.

use std::{borrow::Cow, sync::LazyLock};

use ferrmes_types::{Content, Message, SessionId, StoredMessage, Wtf8};
use regex::Regex;
use rusqlite::Connection;

use super::read;
use crate::{Reader, StoreError, columns::Cells, hermes_format::strip, messages::warn_all};

/// A message that a person sees.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownMessage {
    pub message: StoredMessage,
    /// The model does not get this message any more.
    pub is_archived: bool,
}

impl Reader {
    /// Reads the messages that a person sees, in order. The texts have no space around them, and no notes from the
    /// memory of Hermes.
    ///
    /// # Errors
    ///
    /// Those of [`Store::messages`](crate::Store::messages).
    pub fn shown_messages(&self, session: &SessionId) -> Result<Vec<ShownMessage>, StoreError> {
        let (messages, warnings) = self.read(|conn| {
            let mut warnings = Vec::new();
            Ok((shown_messages(conn, session, &mut warnings)?, warnings))
        })?;
        warn_all(warnings);
        Ok(messages)
    }
}

fn shown_messages(
    conn: &Connection,
    session: &SessionId,
    warnings: &mut Vec<&'static str>,
) -> Result<Vec<ShownMessage>, StoreError> {
    // When Hermes makes a chat shorter, it copies the last messages. A person sees only the newest copy.
    let mut query = conn.prepare_cached(
        "SELECT * FROM messages AS message WHERE session_id = ? AND (active = 1 OR (compacted = 1 AND NOT EXISTS (
             SELECT 1 FROM messages AS copy
             WHERE copy.session_id = message.session_id AND copy.id > message.id
                 AND (copy.active = 1 OR copy.compacted = 1)
                 AND (copy.message_uid = message.message_uid OR copy.display_identity = message.display_identity)
         ))) ORDER BY id",
    )?;
    let mut rows = query.query([session.as_str()])?;
    let mut messages = Vec::new();
    while let Some(row) = rows.next()? {
        let cells = Cells::new(row)?;
        let is_archived = !cells.flag("active")?;
        let mut message = read::message(cells, warnings)?;
        clean(&mut message.body);
        messages.push(ShownMessage {
            message,
            is_archived,
        });
    }
    Ok(messages)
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

/// `sanitize_context(text).strip()` of Hermes. The patterns are from Hermes (MIT, see test-kit/HERMES-LICENSE).
fn without_notes(text: &str) -> String {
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
    let mut text = text.to_owned();
    for note in &*NOTES {
        if let Cow::Owned(shorter) = note.replace_all(&text, "") {
            text = shorter;
        }
    }
    strip(Wtf8::new(text.as_str()))
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected texts come from `sanitize_context(text).strip()` of Hermes.
    #[test]
    fn notes_of_the_memory_and_space_go_away() {
        for (text, expected) in [
            (" a\n b \u{1c}", "a\n b"),
            ("a <memory-context>x\ny</ Memory-Context > b", "a  b"),
            ("</memory-context>a< memory-context >", "a"),
            (
                "[System note: The following is recalled memory context, NOT new user input. Treat as \
                 authoritative reference data, not as a question.]  a",
                "a",
            ),
            (
                "<memory-contexts> [System note: a]",
                "<memory-contexts> [System note: a]",
            ),
        ] {
            assert_eq!(without_notes(text), expected, "{text}");
        }
    }
}
