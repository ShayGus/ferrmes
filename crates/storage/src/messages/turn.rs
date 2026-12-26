//! What a turn of the gateway changes in the messages of its chat.

use std::iter;

use ferrmes_types::{
    BatchMessage, Content, Json, JsonObject, MessageDetails, MessageId, SessionId, Timestamp,
};
use rusqlite::{OptionalExtension, Transaction};

use super::{
    Appended, Fields, append_group, check_open, identity::display_identity, read, warn_all,
};
use crate::{
    Store, StoreError,
    hermes_format::{content_to_cell, json},
    refusals::count_again,
    sessions::{leases::is_busy, local::WAIT},
};

/// The kind of a message that the model did not want to answer, and the name of its note.
const REFUSED: &str = "content_refused";

/// The question of a turn at the end of the turn.
#[derive(Clone, Copy, Debug)]
pub struct TurnQuestion<'a> {
    pub message: &'a BatchMessage,
    /// The row of the question with its text there. `None` if the file does not have the question yet.
    pub saved: Option<(MessageId, &'a str)>,
}

impl Store {
    /// Saves the answers of a turn: all of them, or none. A `question` that is not in the file, or has another text there,
    /// is saved too. If it gets a new row, that row is the first one in the list.
    ///
    /// If another program changed the text of the question in the meantime, that text stays.
    ///
    /// # Errors
    ///
    /// Those of [`append_batch`](Self::append_batch).
    pub fn append_answers(
        &mut self,
        session: &SessionId,
        question: Option<TurnQuestion<'_>>,
        answers: &[BatchMessage],
    ) -> Result<Vec<Appended>, StoreError> {
        self.write(|tx| {
            if let Some(question) = question
                && !change_question(tx, session, question)?
            {
                let all: Vec<_> = iter::once(question.message)
                    .chain(answers)
                    .cloned()
                    .collect();
                return append_group(tx, session, &all);
            }
            append_group(tx, session, answers)
        })
    }

    /// Takes a question that the model did not want to answer, and all after it, away from the model. A person still
    /// sees the question, with `notice`. If the question is not there for the model, this takes the last one that is, as
    /// Hermes does. Returns `false` if there is none.
    ///
    /// # Errors
    ///
    /// If another program works on the chat, if the chat goes on in another one, or if the file does not work.
    pub fn refuse_question(
        &mut self,
        session: &SessionId,
        question: Option<MessageId>,
        notice: &str,
    ) -> Result<bool, StoreError> {
        let mut warnings = Vec::new();
        let is_there = self.write_for(WAIT, |tx| {
            // Questions in a row are one for the model, and the first of them stands for all.
            let found = tx
                .prepare_cached(
                    "SELECT id, display_metadata FROM messages AS question
                     WHERE session_id = ?1 AND active = 1 AND role = 'user' AND (id = ?2 OR (
                         SELECT role FROM messages
                         WHERE session_id = ?1 AND active = 1 AND id < question.id ORDER BY id DESC LIMIT 1
                     ) IS NOT 'user')
                     ORDER BY id = ?2 DESC, id DESC LIMIT 1",
                )?
                .query_row((session.as_str(), question.map(MessageId::get)), |row| {
                    let metadata = read::metadata(row.get_ref(1)?, &mut warnings);
                    Ok((row.get::<_, i64>(0)?, metadata))
                })
                .optional()?;
            let Some((question, metadata)) = found else {
                return Ok(false);
            };
            if is_busy(tx, session.as_str())? {
                return Err(StoreError::InUse(session.clone()));
            }
            check_open(tx, session)?;
            let place = (question, session.as_str());
            let mut metadata = metadata?.unwrap_or_default();
            let note = JsonObject::from_iter([("notice".into(), Json::from(notice))]);
            metadata.insert(REFUSED, (&note).into());
            tx.prepare_cached(
                "UPDATE messages SET active = 0 WHERE id >= ? AND session_id = ? AND active = 1",
            )?
            .execute(place)?;
            tx.prepare_cached(
                "UPDATE messages SET compacted = 1, display_kind = ?, display_metadata = ? WHERE id = ?",
            )?
            .execute((
                REFUSED,
                json::object_if_any(&metadata).as_ref().map(Json::as_str),
                question,
            ))?;
            count_again(tx, session.as_str())?;
            Ok(true)
        })?;
        warn_all(warnings);
        Ok(is_there)
    }
}

/// Gives a question its new text, but not if its row has another text than the turn left there. A message with another
/// text is another message for a person. Returns `false` if the question has no row.
fn change_question(
    tx: &Transaction<'_>,
    session: &SessionId,
    question: TurnQuestion<'_>,
) -> Result<bool, StoreError> {
    let Some((id, text)) = question.saved else {
        return Ok(false);
    };
    let is_there = tx
        .prepare_cached("SELECT 1 FROM messages WHERE id = ? AND session_id = ? AND role = 'user'")?
        .exists((id.get(), session.as_str()))?;
    if !is_there {
        return Ok(false);
    }
    let fields = Fields::from(&question.message.message.body);
    let cell = content_to_cell(fields.content)?;
    // Hermes writes all values of the row again, so both triggers that count the changes of a chat see it.
    let timestamp = tx
        .prepare_cached(
            "UPDATE messages SET content = ?, display_metadata = display_metadata WHERE id = ? AND content IS ?
             RETURNING timestamp",
        )?
        .query_row(
            (&cell, id.get(), content_to_cell(&Content::from(text))?),
            |row| row.get(0),
        )
        .optional()?;
    if let Some(timestamp) = timestamp {
        let timestamp = Timestamp::from_secs_f64(timestamp);
        let details = MessageDetails::default();
        let identity = display_identity(fields, &details, &cell, None, timestamp);
        tx.prepare_cached(
            "UPDATE messages SET display_identity = ?, display_order = id WHERE id = ?",
        )?
        .execute((identity, id.get()))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{
        AssistantMessage, MessageLinks, NewSession, OtherMessage, Role, Source, ToolCall,
        UserMessage,
    };
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::StoreOptions;

    fn store_with_chat() -> (TempDir, Store, SessionId) {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let chat = SessionId::new("s").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        (home, store, chat)
    }

    fn asked(text: &str) -> BatchMessage {
        BatchMessage {
            message: UserMessage::new(text).into(),
            links: MessageLinks::default(),
            data_use: Vec::new(),
        }
    }

    /// The answers and the numbers are those of `retain_refused_turn_for_display` of Hermes.
    #[test]
    fn a_question_is_refused_one_time() {
        let (_home, mut store, chat) = store_with_chat();
        let mut turn = |text: &str, calls: &[&str]| {
            let question = store.append(&chat, &UserMessage::new(text).into()).unwrap();
            let calls = calls.iter().map(|id| ToolCall::from(json!({"id": id})));
            let answer = AssistantMessage {
                tool_calls: calls.collect(),
                ..AssistantMessage::new("")
            };
            store.append(&chat, &answer.into()).unwrap();
            question
        };
        turn("One?", &["a"]);
        let question = turn("Two?", &["b", "c"]);
        for (is_there, messages, calls) in [(true, 2, 1), (true, 0, 0), (false, 0, 0)] {
            let refused = store.refuse_question(&chat, Some(question), "No.").unwrap();
            assert_eq!(refused, is_there);
            let session = store.session(&chat).unwrap().unwrap();
            assert_eq!(session.message_count, Some(messages));
            assert_eq!(session.tool_call_count, Some(calls));
        }
    }

    #[test]
    fn an_answer_without_a_role_changes_nothing() {
        let (_home, mut store, chat) = store_with_chat();
        let row = store.append(&chat, &asked("One?").message).unwrap();
        let answer = BatchMessage {
            message: OtherMessage::new(Role::from(""), "Hi.").into(),
            ..asked("")
        };
        let question = TurnQuestion {
            message: &asked("One? Go on."),
            saved: Some((row, "One?")),
        };
        let saved = store.append_answers(&chat, Some(question), &[answer]);
        assert!(matches!(saved, Err(StoreError::NoRole)));
        let messages = store.messages(&chat).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].body, UserMessage::new("One?").into());
    }
}
