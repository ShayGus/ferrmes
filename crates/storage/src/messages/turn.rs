//! What a turn of the gateway changes in the messages of its chat.

use std::{iter, slice};

use ferrmes_types::{
    BatchMessage, Content, Json, JsonObject, Message, MessageDetails, MessageId, SessionId,
    Timestamp,
};
use rusqlite::{OptionalExtension, Transaction};

use super::{
    Appended, Fields, append_group, check_open,
    identity::display_identity,
    read,
    view::{ACTIVE, ShownMessage, messages_of, remove_reviews},
    warn_all,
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
    /// If another program changed the question in the meantime, it stays as it is.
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
            let is_there = tx
                .prepare_cached(
                    "SELECT 1 FROM messages WHERE id = ? AND session_id = ? AND active = 1 AND role = 'user'",
                )?
                .exists((question.map(MessageId::get), session.as_str()))?;
            let question = question.filter(|_| is_there).map(MessageId::get);
            let Some(question) = question.map_or_else(|| last_question(tx, session), |id| Ok(Some(id)))? else {
                return Ok(false);
            };
            let metadata = tx
                .prepare_cached("SELECT display_metadata FROM messages WHERE id = ?")?
                .query_row([question], |row| Ok(read::metadata(row.get_ref(0)?, &mut warnings)))?;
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

/// Says at the end of a turn why it stopped. The note takes the place of the one that the turn has already, or comes
/// after the messages of the turn. `last_row` is the last row before the turn.
pub(crate) fn add_stop_note(
    tx: &Transaction<'_>,
    session: &SessionId,
    last_row: i64,
    note: &BatchMessage,
) -> Result<(), StoreError> {
    let last_note = tx
        .prepare_cached(
            "SELECT id, role = 'assistant' AND display_kind IS ? AND id > ? FROM messages
             WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system')
             ORDER BY id DESC LIMIT 1",
        )?
        .query_row(
            (
                &note.message.details.display_kind,
                last_row,
                session.as_str(),
            ),
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<bool>>(1)?)),
        )
        .optional()?;
    if let Some((id, Some(true))) = last_note {
        let cell = content_to_cell(Fields::from(&note.message.body).content)?;
        tx.prepare_cached("UPDATE messages SET content = ?, display_metadata = NULL WHERE id = ?")?
            .execute((cell, id))?;
    } else {
        append_group(tx, session, slice::from_ref(note))?;
    }
    Ok(())
}

/// The last question of a person that the model gets. Questions in a row are one for the model, and the first of them
/// stands for all.
fn last_question(tx: &Transaction<'_>, session: &SessionId) -> Result<Option<i64>, StoreError> {
    // A person does not write these (Hermes, MIT, see test-kit/HERMES-LICENSE).
    const NOTES: [&str; 2] = [
        "[System: The previous response was cut off by a network error mid-stream",
        "[System: Your previous response was truncated by the output length limit.",
    ];
    let is_from_user = |shown: &ShownMessage| matches!(shown.message.body, Message::User(_));
    let is_question = |shown: &ShownMessage| {
        let kind = shown.message.details.display_kind.as_deref();
        let is_note = matches!(&shown.message.body, Message::User(message)
            if matches!(&message.content, Content::Text(text)
                if text.is_empty() || NOTES.iter().any(|note| text.starts_with(note))));
        is_from_user(shown)
            && !is_note
            && kind.is_none_or(|kind| kind.is_empty() || kind == "steer")
    };
    let mut messages = messages_of(tx, session, ACTIVE, &mut Vec::new())?;
    remove_reviews(&mut messages);
    let mut turns = messages.chunk_by(|one, next| is_from_user(one) && is_from_user(next));
    let last = turns.rfind(|turn| is_question(&turn[0]));
    Ok(last.map(|turn| turn[0].message.id.get()))
}

/// Gives a question its new text, but not if its row has other values than the turn left there. A message with another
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
    // Hermes writes all values of the row again, so both triggers that count the changes of a chat see it. A question has
    // none of the values after its text, but another program can add one.
    let timestamp = tx
        .prepare_cached(
            "UPDATE messages SET content = ?, display_metadata = display_metadata WHERE id = ? AND content IS ?
                 AND COALESCE(tool_call_id, tool_calls, tool_name, effect_disposition, token_count, finish_reason,
                     reasoning, reasoning_content, reasoning_details, codex_message_items, absorbed_message_uids,
                     tool_call_uids) IS NULL
                 AND NOT COALESCE(observed, 0) AND NOT COALESCE(_compressed_summary, 0)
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
