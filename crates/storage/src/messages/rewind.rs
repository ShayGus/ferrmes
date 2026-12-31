//! Takes the last questions of a person back, with all that came after them (`/undo` and `/retry`).
//!
//! The rules and the texts are those of `persistence/sqlite/conversation/_store/rewind.py` and `session_rules/turns.py`
//! of Hermes (MIT, see test-kit/HERMES-LICENSE).

use ferrmes_types::{Content, Json, SessionId};
use rusqlite::Transaction;

use super::{
    author::{self, STEER},
    check_open,
    turn::{Question, active_rows, questions},
};
use crate::{
    Store, StoreError,
    refusals::count_again,
    sessions::{leases::is_busy, local::WAIT},
};

/// What the chat lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewound {
    pub messages: usize,
    pub turns: usize,
    /// The first question that went away.
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum RewindError {
    /// The question has more than its text, so nobody can send it again as a text.
    #[error("{0}")]
    NotText(&'static str),
    #[error("{0}")]
    Store(#[from] StoreError),
}

impl From<rusqlite::Error> for RewindError {
    fn from(problem: rusqlite::Error) -> Self {
        Self::Store(problem.into())
    }
}

impl Store {
    /// Takes the last `turns` questions away, or all if there are fewer. Nobody sees them any more, and they stay in the
    /// file. `None`: the chat has no question of a person.
    ///
    /// # Errors
    ///
    /// If another program works on the chat, if the chat goes on in another one, or if the file does not work.
    pub fn undo_turns(
        &mut self,
        session: &SessionId,
        turns: usize,
    ) -> Result<Option<Rewound>, StoreError> {
        let text = |question: &Question| {
            let texts = question.texts.iter().map(author::text_of);
            let texts = texts.filter(|text| !text.is_empty());
            Ok(texts.collect::<Vec<_>>().join("\n\n"))
        };
        self.rewind(session, turns, text)
    }

    /// Takes the last question away, so a person can send its text again.
    ///
    /// # Errors
    ///
    /// Those of [`undo_turns`](Self::undo_turns), and [`RewindError::NotText`] if the text alone is not the question. The
    /// chat stays as it is then.
    pub fn take_last_question(
        &mut self,
        session: &SessionId,
    ) -> Result<Option<Rewound>, RewindError> {
        self.rewind(session, 1, |question| {
            let texts = question.texts.iter().map(plain_text);
            let text = texts.collect::<Result<Vec<_>, _>>()?.join("\n\n");
            if text.trim().is_empty() {
                return Err(RewindError::NotText("retry found no text to send"));
            }
            Ok(text)
        })
    }

    fn rewind<E: From<StoreError>>(
        &mut self,
        session: &SessionId,
        turns: usize,
        text_of: impl Fn(&Question) -> Result<String, E>,
    ) -> Result<Option<Rewound>, E> {
        let before = self.read(|conn| Ok(active_rows(conn, session)?))?;
        let mut problem = None;
        let rewound = self.write_for(WAIT, |tx| {
            // A message that came while this waited for the file is not what the person wants to take back.
            if active_rows(tx, session)? != before {
                return Err(StoreError::InUse(session.clone()));
            }
            let questions = questions(tx, session)?;
            let place = questions.len().saturating_sub(turns.max(1));
            let Some(question) = questions.get(place) else {
                return Ok(None);
            };
            let text = match text_of(question) {
                Ok(text) => text,
                Err(error) => {
                    problem = Some(error);
                    return Ok(None);
                }
            };
            if is_busy(tx, session.as_str())? {
                return Err(StoreError::InUse(session.clone()));
            }
            check_open(tx, session)?;
            let messages = hide_from(tx, session, question.row)?;
            count_again(tx, session.as_str())?;
            Ok(Some(Rewound {
                messages,
                turns: questions.len() - place,
                text,
            }))
        })?;
        problem.map_or(Ok(rewound), Err)
    }
}

/// Nobody sees the messages from this one on. The copy of a hint that went away must not come back in its place.
fn hide_from(tx: &Transaction<'_>, session: &SessionId, row: i64) -> Result<usize, StoreError> {
    tx.prepare_cached(
        "UPDATE messages SET compacted = 0
         WHERE session_id = ?1 AND active = 0 AND compacted = 1 AND display_kind = ?3 AND display_order > id
             AND display_order IN (SELECT id FROM messages
                 WHERE session_id = ?1 AND active = 1 AND display_kind = ?3 AND id >= ?2)",
    )?
    .execute((session.as_str(), row, STEER))?;
    Ok(tx
        .prepare_cached(
            "UPDATE messages SET active = 0 WHERE session_id = ? AND id >= ? AND active = 1",
        )?
        .execute((session.as_str(), row))?)
}

/// `retryable_user_text`: each part as it is, and nothing between the parts.
fn plain_text(content: &Content) -> Result<String, RewindError> {
    const NO_TEXT: RewindError = RewindError::NotText("retry does not support non-text content");
    let json = match content {
        Content::Text(text) => return Ok(text.clone()),
        Content::Empty | Content::Bytes(_) => return Err(NO_TEXT),
        Content::Json(json) => json,
    };
    let parts = json.to_items().ok_or(NO_TEXT)?;
    parts.iter().map(plain_part).collect()
}

fn plain_part(part: &Json) -> Result<String, RewindError> {
    if let Some(text) = part.to_text() {
        return Ok(text.into_string_lossy());
    }
    let Some(fields) = part.to_object() else {
        return Err(RewindError::NotText(
            "retry does not support non-text content",
        ));
    };
    let kind = fields.get("type").map(Json::as_str);
    if !matches!(
        kind,
        Some("\"text\"" | "\"input_text\"" | "\"output_text\"")
    ) {
        return Err(RewindError::NotText(
            "retry does not support media or unknown content parts",
        ));
    }
    if fields
        .iter()
        .any(|(name, _)| !matches!(name.as_str(), Ok("type" | "text")))
    {
        return Err(RewindError::NotText(
            "retry cannot losslessly flatten annotated text parts",
        ));
    }
    let text = fields.get("text").and_then(Json::to_text);
    text.map(ferrmes_types::Wtf8Buf::into_string_lossy)
        .ok_or(RewindError::NotText("retry text parts must contain text"))
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{AssistantMessage, NewSession, Source, UserMessage};
    use tempfile::TempDir;

    use super::*;
    use crate::StoreOptions;

    fn chat_with(questions: &[Content]) -> (TempDir, Store, SessionId) {
        let home = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(&home.path().join("state.db"), StoreOptions::default()).unwrap();
        let chat = SessionId::new("20260707_120000_1a2b3c4d").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("telegram").unwrap());
        store.create_session(&session).unwrap();
        for (number, question) in questions.iter().enumerate() {
            let question = UserMessage {
                content: question.clone(),
                ..UserMessage::new("")
            };
            store.append(&chat, &question.into()).unwrap();
            let answer = AssistantMessage::new(format!("answer {number}"));
            store.append(&chat, &answer.into()).unwrap();
        }
        (home, store, chat)
    }

    fn texts(all: &[&str]) -> Vec<Content> {
        all.iter().map(|text| Content::from(*text)).collect()
    }

    fn rewound(messages: usize, turns: usize, text: &str) -> Rewound {
        Rewound {
            messages,
            turns,
            text: text.to_owned(),
        }
    }

    /// `/undo N` of Hermes: a number above the number of the questions takes all of them.
    #[test]
    fn undo_takes_back_the_last_questions_with_their_answers() {
        for (turns, expected, left) in [
            (1, rewound(2, 1, "Third?"), 4),
            (2, rewound(4, 2, "Second?"), 2),
            (9, rewound(6, 3, "First?"), 0),
        ] {
            let (_home, mut store, chat) = chat_with(&texts(&["First?", "Second?", "Third?"]));
            assert_eq!(store.undo_turns(&chat, turns).unwrap(), Some(expected));
            assert_eq!(store.messages(&chat).unwrap().len(), left);
            let shown = store.reader().unwrap().shown_messages(&chat).unwrap();
            assert_eq!(
                shown.unwrap().len(),
                left,
                "a person does not see them any more"
            );
        }
    }

    #[test]
    fn a_chat_without_a_question_has_nothing_to_undo() {
        let (_home, mut store, chat) = chat_with(&[]);
        assert_eq!(store.undo_turns(&chat, 1).unwrap(), None);
        assert_eq!(store.take_last_question(&chat).unwrap(), None);
    }

    /// Two questions without an answer between them are one for the model, so they go away together.
    #[test]
    fn two_questions_in_a_row_are_one_turn() {
        let (_home, mut store, chat) = chat_with(&texts(&["First?"]));
        for text in ["Are you there?", "Hello?"] {
            store.append(&chat, &UserMessage::new(text).into()).unwrap();
        }
        let expected = rewound(2, 1, "Are you there?\n\nHello?");
        assert_eq!(store.undo_turns(&chat, 1).unwrap(), Some(expected));
    }

    /// `/retry` of Hermes sends only the text again, so it leaves a question with a photo in the chat.
    #[test]
    fn a_question_with_a_photo_is_not_sent_again() {
        let photo = Json::parse(
            r#"[{"type":"text","text":"What is this?"},{"type":"image_url","image_url":{"url":"data:image/png;base64,AA=="}}]"#,
        );
        let (_home, mut store, chat) = chat_with(&[Content::Json(photo.unwrap())]);
        let refused = store.take_last_question(&chat).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "retry does not support media or unknown content parts"
        );
        assert_eq!(store.messages(&chat).unwrap().len(), 2);
        let parts = Json::parse(r#"[{"type":"text","text":"a"},{"type":"text","text":"b"}]"#);
        let (_home, mut store, chat) = chat_with(&[Content::Json(parts.unwrap())]);
        let taken = store.take_last_question(&chat).unwrap();
        assert_eq!(taken, Some(rewound(2, 1, "ab")));
    }
}
