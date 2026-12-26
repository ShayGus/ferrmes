//! What a turn of the gateway changes in the messages of its chat.

use ferrmes_types::{
    BatchMessage, Content, Json, JsonObject, MessageDetails, MessageId, Role, SessionId, Timestamp,
};
use rusqlite::{OptionalExtension, Transaction};

use super::{Appended, Fields, append_group, identity::display_identity, read, warn_all};
use crate::{
    Store, StoreError,
    hermes_format::{content_to_cell, json},
    sessions::local::WAIT,
};

/// The kind of a message that the model did not want to answer, and the name of its note.
const REFUSED: &str = "content_refused";

impl Store {
    /// Saves the answers of a turn: all of them, or none. If the turn put a text after its question, `question` has the
    /// row and the new text of it.
    ///
    /// # Errors
    ///
    /// Those of [`append_batch`](Self::append_batch).
    pub fn append_answers(
        &mut self,
        session: &SessionId,
        question: Option<(MessageId, &str)>,
        answers: &[BatchMessage],
    ) -> Result<Vec<Appended>, StoreError> {
        self.write(|tx| {
            if let Some((id, text)) = question {
                change_question(tx, session, id, text)?;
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
    /// If the file does not work.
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
            tx.prepare_cached(
                "UPDATE sessions SET rewind_count = COALESCE(rewind_count, 0) + 1, message_count =
                     (SELECT COUNT(*) FROM messages WHERE session_id = sessions.id AND active = 1) WHERE id = ?",
            )?
            .execute([session.as_str()])?;
            Ok(true)
        })?;
        warn_all(warnings);
        Ok(is_there)
    }
}

/// Gives a question another text. A message with another text is another message for a person.
fn change_question(
    tx: &Transaction<'_>,
    session: &SessionId,
    id: MessageId,
    text: &str,
) -> Result<(), StoreError> {
    let content = Content::from(text);
    let cell = content_to_cell(&content)?;
    // Hermes writes all values of the row again, so both triggers that count the changes of a chat see it.
    let timestamp = tx
        .prepare_cached(
            "UPDATE messages SET content = ?, display_metadata = display_metadata WHERE id = ? AND session_id = ?
             RETURNING timestamp",
        )?
        .query_row((&cell, id.get(), session.as_str()), |row| row.get(0))
        .optional()?;
    if let Some(timestamp) = timestamp {
        let fields = Fields::new(&Role::User, &content);
        let timestamp = Timestamp::from_secs_f64(timestamp);
        let details = MessageDetails::default();
        let identity = display_identity(fields, &details, &cell, None, timestamp);
        tx.prepare_cached(
            "UPDATE messages SET display_identity = ?, display_order = id WHERE id = ?",
        )?
        .execute((identity, id.get()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source, UserMessage};

    use super::*;
    use crate::StoreOptions;

    /// The answers are those of `retain_refused_turn_for_display` of Hermes.
    #[test]
    fn a_question_is_refused_one_time() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let chat = SessionId::new("s").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        let question = UserMessage::new("One?").into();
        let question = store.append(&chat, &question).unwrap();
        for is_there in [true, false] {
            let refused = store.refuse_question(&chat, Some(question), "No.").unwrap();
            assert_eq!(refused, is_there);
        }
    }
}
