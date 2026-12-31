//! What a turn of the gateway changes in the messages of its chat.

use std::{iter, slice};

use ferrmes_types::{
    BatchMessage, Content, Json, JsonObject, Message, MessageDetails, MessageId, SessionId,
    Timestamp,
};
use rusqlite::{Connection, OptionalExtension, Transaction, types::Value};

use super::{
    Appended, Fields, append_group, author, check_open,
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
        if let Some(question) = question {
            super::checked_fields(&question.message.message)?;
        }
        for answer in answers {
            super::checked_fields(&answer.message)?;
        }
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

    /// Takes the last question of a person, that the model did not want to answer, and all after it, away from the
    /// model. A person still sees the question, with `notice`. Returns `false` if there is no question.
    ///
    /// # Errors
    ///
    /// If another program works on the chat, if the chat goes on in another one, or if the file does not work.
    pub fn refuse_question(
        &mut self,
        session: &SessionId,
        notice: &str,
    ) -> Result<bool, StoreError> {
        let mut warnings = Vec::new();
        let before = self.read(|conn| Ok(active_rows(conn, session)?))?;
        let is_there = self.write_for(WAIT, |tx| {
            // A message that came while this waited for the file is not a part of the refused turn.
            if active_rows(tx, session)? != before {
                return Err(StoreError::InUse(session.clone()));
            }
            let Some(question) = questions(tx, session)?.last().map(|question| question.row) else {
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

/// The last message of a chat that the model gets.
pub(crate) struct Tail {
    pub(crate) id: i64,
    pub(crate) role: String,
    pub(crate) has_calls: bool,
    display_kind: Option<String>,
}

pub(crate) fn tail_of(conn: &Connection, session: &SessionId) -> rusqlite::Result<Option<Tail>> {
    conn.prepare_cached(
        "SELECT id, role, COALESCE(tool_calls, '') NOT IN ('', '[]'), display_kind FROM messages
         WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system')
         ORDER BY id DESC LIMIT 1",
    )?
    .query_row([session.as_str()], |row| {
        Ok(Tail {
            id: row.get(0)?,
            role: row.get(1)?,
            has_calls: row.get(2)?,
            display_kind: row.get(3)?,
        })
    })
    .optional()
}

/// Says at the end of a turn why it stopped. The note takes the place of the one that the turn has already, or comes
/// after the messages of the turn. `last_row` is the last row before the turn.
pub(crate) fn add_stop_note(
    tx: &Transaction<'_>,
    session: &SessionId,
    last_row: i64,
    note: &BatchMessage,
) -> Result<(), StoreError> {
    let is_same = |tail: &Tail| {
        tail.role == "assistant"
            && tail.display_kind == note.message.details.display_kind
            && tail.id > last_row
    };
    let Some(tail) = tail_of(tx, session)?.filter(is_same) else {
        return add_note(tx, session, note);
    };
    let cell = content_to_cell(Fields::from(&note.message.body).content)?;
    tx.prepare_cached("UPDATE messages SET content = ?, display_metadata = NULL WHERE id = ?")?
        .execute((cell, tail.id))?;
    Ok(())
}

pub(crate) fn add_note(
    tx: &Transaction<'_>,
    session: &SessionId,
    note: &BatchMessage,
) -> Result<(), StoreError> {
    append_group(tx, session, slice::from_ref(note))?;
    Ok(())
}

/// The numbers of the messages that the model gets. In a file of an older Hermes, they can be texts.
pub(super) fn active_rows(conn: &Connection, session: &SessionId) -> rusqlite::Result<Vec<Value>> {
    conn.prepare_cached("SELECT id FROM messages WHERE session_id = ? AND active = 1 ORDER BY id")?
        .query_map([session.as_str()], |row| row.get(0))?
        .collect()
}

/// A question of a person that the model gets.
pub(super) struct Question {
    pub(super) row: i64,
    /// More than one if the person asked again before an answer came.
    pub(super) texts: Vec<Content>,
}

/// The questions of the chat. Questions in a row are one for the model, and the first of them stands for all. The
/// summary of a chat stands for itself.
pub(super) fn questions(
    tx: &Transaction<'_>,
    session: &SessionId,
) -> Result<Vec<Question>, StoreError> {
    let is_from_user = |shown: &ShownMessage| matches!(&shown.message.body, Message::User(user) if !author::is_summary(&user.content));
    let mut messages = messages_of(tx, session, ACTIVE, &mut Vec::new())?;
    remove_reviews(&mut messages);
    let mut questions = Vec::new();
    for turn in messages.chunk_by(|one, next| is_from_user(one) && is_from_user(next)) {
        let mut texts = Vec::new();
        for shown in turn.iter().filter(|shown| is_from_user(shown)) {
            let content = Fields::from(&shown.message.body).content;
            let kind = shown.message.details.display_kind.as_deref();
            if author::is_from_person(content, kind)? {
                texts.push(content.clone());
            }
        }
        if !texts.is_empty() {
            // A mark before a plain question does not stand for that question. Two marks keep the first.
            let row = addressable(turn)?;
            questions.push(Question { row, texts });
        }
    }
    Ok(questions)
}

/// The row a refusal addresses. Hermes keeps the plain question when the row before it is only a mark.
fn addressable(turn: &[ShownMessage]) -> Result<i64, StoreError> {
    let mut id = &turn[0].message.id;
    let mut marker = display_kind(&turn[0]);
    for shown in turn.iter().skip(1) {
        let next = display_kind(shown);
        if marker.is_some() && next.is_none() {
            id = &shown.message.id;
            marker = None;
        }
    }
    id.sqlite_id()
        .map(MessageId::get)
        .ok_or(StoreError::TooLarge)
}

fn display_kind(shown: &ShownMessage) -> Option<&str> {
    shown
        .message
        .details
        .display_kind
        .as_deref()
        .filter(|kind| !kind.is_empty())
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
        let identity = display_identity(fields, &details, &cell, None, timestamp)?;
        tx.prepare_cached(
            "UPDATE messages SET display_identity = ?, display_order = id WHERE id = ?",
        )?
        .execute((identity, id.get()))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use ferrmes_types::{
        AssistantMessage, Content, MessageDetails, MessageLinks, NewMessage, NewSession,
        OtherMessage, Role, Source, ToolCall, ToolMessage, UserMessage,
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
            replay: ferrmes_types::BatchReplay::Fresh,
        }
    }

    const NOTICE: &str =
        "This message was refused by the model's safety filter — try a different query.";

    fn rows_of(store: &Store) -> Vec<(String, Option<String>, i64, i64)> {
        store
            .read(|conn| {
                let mut query = conn.prepare(
                    "SELECT content, display_kind, active, compacted FROM messages ORDER BY id",
                )?;
                let rows = query
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .unwrap()
    }

    /// An answered question, and the question that the model did not want to answer.
    fn store_with_refused_question() -> (TempDir, Store, SessionId) {
        let (home, mut store, chat) = store_with_chat();
        for message in [
            UserMessage::new("hello").into(),
            AssistantMessage::new("hi there").into(),
            UserMessage::new("the request the filter blocked").into(),
        ] {
            store.append(&chat, &message).unwrap();
        }
        (home, store, chat)
    }

    /// The messages that the model gets no more are only in the list for the person.
    fn check_refused(store: &Store, chat: &SessionId) {
        let for_model = store.messages(chat).unwrap();
        let for_model: Vec<&Message> = for_model.iter().map(|message| &message.body).collect();
        let answered = [
            &UserMessage::new("hello").into(),
            &AssistantMessage::new("hi there").into(),
        ];
        assert_eq!(for_model, answered);

        let shown = store.reader().unwrap().shown_messages(chat);
        let shown = shown.unwrap().unwrap();
        let [first, second, refused] = &shown[..] else {
            panic!("{shown:?}");
        };
        assert_eq!([&first.message.body, &second.message.body], answered);
        for message in [first, second] {
            assert_eq!(message.message.details.display_kind, None);
        }
        let question = UserMessage::new("the request the filter blocked");
        assert_eq!(refused.message.body, question.into());
        let details = &refused.message.details;
        assert_eq!(details.display_kind.as_deref(), Some(REFUSED));
        let note = JsonObject::from_iter([("notice".into(), Json::from(NOTICE))]);
        assert_eq!(details.display_metadata.get(REFUSED), Some(&(&note).into()));
    }

    /// `test_refused_turn_leaves_the_model_but_stays_in_the_display` in
    /// `tests/persistence_sqlite/core/test_retain_refused_turn.py` of Hermes.
    #[test]
    fn a_refused_turn_leaves_the_model_but_stays_in_the_display() {
        let (_home, mut store, chat) = store_with_refused_question();
        let call = json!({"id": "t1", "type": "function", "function": {"name": "shell", "arguments": "{}"}});
        let calls = AssistantMessage {
            tool_calls: vec![call.into()],
            ..AssistantMessage::new("")
        };
        let result = ToolMessage {
            call_id: Some("t1".into()),
            ..ToolMessage::new("ran")
        };
        for message in [calls.into(), result.into()] {
            store.append(&chat, &message).unwrap();
        }
        assert!(store.refuse_question(&chat, NOTICE).unwrap());
        check_refused(&store, &chat);
    }

    /// `test_refused_turn_survives_a_simulated_reopen` in `tests/persistence_sqlite/core/test_retain_refused_turn.py` of
    /// Hermes.
    #[test]
    fn a_refused_turn_is_still_refused_after_a_new_open() {
        let (home, mut store, chat) = store_with_refused_question();
        assert!(store.refuse_question(&chat, NOTICE).unwrap());
        store.close().unwrap();
        let path = home.path().join("state.db");
        let store = Store::open(&path, StoreOptions::default()).unwrap();
        check_refused(&store, &chat);
    }

    /// `test_retain_reports_false_without_a_user_turn` in `tests/persistence_sqlite/core/test_retain_refused_turn.py` of
    /// Hermes.
    #[test]
    fn a_chat_without_a_question_has_nothing_to_refuse() {
        let (_home, mut store, chat) = store_with_chat();
        assert!(!store.refuse_question(&chat, NOTICE).unwrap());
    }
    /// The answers and the numbers are those of `retain_refused_turn_for_display` of Hermes.
    #[test]
    fn a_question_is_refused_one_time() {
        let (_home, mut store, chat) = store_with_chat();
        let mut turn = |text: &str, calls: &[&str]| {
            store.append(&chat, &UserMessage::new(text).into()).unwrap();
            let calls = calls.iter().map(|id| ToolCall::from(json!({"id": id})));
            let answer = AssistantMessage {
                tool_calls: calls.collect(),
                ..AssistantMessage::new("")
            };
            store.append(&chat, &answer.into()).unwrap();
        };
        turn("One?", &["a"]);
        turn("Two?", &["b", "c"]);
        for (is_there, messages, calls) in [(true, 2, 1), (true, 0, 0), (false, 0, 0)] {
            let refused = store.refuse_question(&chat, "No.").unwrap();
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

    /// The answers are those of `retain_refused_turn_for_display` of Hermes.
    #[test]
    fn a_summary_is_no_question() {
        const SUMMARY: &str = "[CONTEXT SUMMARY]: The person asked.";
        for (messages, refused) in [
            (&["One?", "", SUMMARY, ""][..], Some("One?")),
            (&["One?", "", SUMMARY], Some("One?")),
            (&[SUMMARY, "Two?"], Some("Two?")),
            (&["One?", "", "Two?", SUMMARY], Some("Two?")),
            (&[SUMMARY], None),
        ] {
            let (_home, mut store, chat) = store_with_chat();
            for text in messages {
                let message = if text.is_empty() {
                    AssistantMessage::new("Hi.").into()
                } else {
                    asked(text).message
                };
                store.append(&chat, &message).unwrap();
            }
            let is_there = store.refuse_question(&chat, "No.").unwrap();
            let shown = store.reader().unwrap().shown_messages(&chat);
            let shown = shown.unwrap().unwrap();
            let is_refused = |shown: &&ShownMessage| {
                shown.message.details.display_kind.as_deref() == Some(REFUSED)
            };
            let hidden = shown.iter().find(is_refused);
            let hidden = hidden.map(|shown| Fields::from(&shown.message.body).content);
            assert_eq!(is_there, refused.is_some());
            assert_eq!(hidden, refused.map(Content::from).as_ref());
        }
    }

    /// Point 2 of ferrmes-7th.28. A question before a mark stays the one that is hidden.
    /// Hermes keeps that row: a mark after a plain question does not become the address.
    #[test]
    fn a_question_before_a_mark_is_the_one_that_is_hidden() {
        let (_home, mut store, chat) = store_with_chat();
        store
            .append(&chat, &UserMessage::new("the question").into())
            .unwrap();
        let mark = NewMessage {
            details: MessageDetails {
                display_kind: Some("model_switch".to_owned()),
                ..MessageDetails::default()
            },
            ..UserMessage::new("[System: switched]").into()
        };
        store.append(&chat, &mark).unwrap();
        assert!(store.refuse_question(&chat, NOTICE).unwrap());
        // Hermes keeps the question on screen as content_refused and leaves the later mark inactive, still a mark.
        let rows = store
            .read(|conn| {
                let mut query = conn.prepare(
                    "SELECT content, display_kind, active, compacted FROM messages ORDER BY id",
                )?;
                let rows = query
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .unwrap();
        assert_eq!(
            rows,
            vec![
                ("the question".to_owned(), Some(REFUSED.to_owned()), 0, 1),
                (
                    "[System: switched]".to_owned(),
                    Some("model_switch".to_owned()),
                    0,
                    0
                ),
            ]
        );
    }

    /// Point 2 of ferrmes-7th.28. A mark before a plain question does not stand for that question.
    /// Hermes `test_repair_marker_user_merge_keeps_plain_row_addressable`.
    #[test]
    fn a_mark_before_a_question_hides_the_question() {
        let (_home, mut store, chat) = store_with_chat();
        let mark = NewMessage {
            details: MessageDetails {
                display_kind: Some("model_switch".to_owned()),
                ..MessageDetails::default()
            },
            ..UserMessage::new("[System: switched]").into()
        };
        store.append(&chat, &mark).unwrap();
        store
            .append(&chat, &UserMessage::new("the question").into())
            .unwrap();
        assert!(store.refuse_question(&chat, NOTICE).unwrap());
        let rows = rows_of(&store);
        assert_eq!(
            rows,
            vec![
                (
                    "[System: switched]".to_owned(),
                    Some("model_switch".to_owned()),
                    1,
                    0
                ),
                ("the question".to_owned(), Some(REFUSED.to_owned()), 0, 1),
            ]
        );
    }

    /// The first of two plain questions stands for both. A later plain question is not a new address.
    #[test]
    fn two_plain_questions_hide_from_the_first() {
        let (_home, mut store, chat) = store_with_chat();
        store
            .append(&chat, &UserMessage::new("first").into())
            .unwrap();
        store
            .append(&chat, &UserMessage::new("second").into())
            .unwrap();
        assert!(store.refuse_question(&chat, NOTICE).unwrap());
        let rows = rows_of(&store);
        assert_eq!(rows[0].1.as_deref(), Some(REFUSED));
        assert_eq!(rows[0].0, "first");
        assert_eq!(rows[1].2, 0);
    }

    /// Hermes says "active transcript changed before the rewind could be persisted" for a message that the model gets.
    #[test]
    fn a_message_that_came_in_the_meantime_is_not_refused() {
        for is_active in [true, false] {
            let (home, mut store, chat) = store_with_chat();
            store.append(&chat, &asked("One?").message).unwrap();
            let (holds, held) = mpsc::channel();
            let path = home.path().join("state.db");
            let other = thread::spawn(move || {
                let file = Connection::open(path).unwrap();
                file.execute_batch("BEGIN IMMEDIATE").unwrap();
                let add = "INSERT INTO messages (session_id, role, content, timestamp, active)
                     VALUES ('s', 'user', 'Another?', 1, ?)";
                file.execute(add, [is_active]).unwrap();
                holds.send(()).unwrap();
                thread::sleep(Duration::from_millis(500));
                file.execute_batch("COMMIT").unwrap();
            });
            held.recv().unwrap();
            let refused = store.refuse_question(&chat, "No.");
            other.join().unwrap();
            assert_eq!(matches!(refused, Err(StoreError::InUse(_))), is_active);
            assert_eq!(matches!(refused, Ok(true)), !is_active);
        }
    }

    /// Point 6 of ferrmes-7th.28. Hermes refuses a message with no role when the message is made,
    /// before the wait for the file. The same is true for the answers of a turn.
    #[test]
    fn a_message_without_a_role_is_refused_while_the_file_is_held() {
        let (home, mut store, chat) = store_with_chat();
        let path = home.path().join("state.db");
        let (holds, held) = mpsc::channel();
        let other = thread::spawn(move || {
            let file = Connection::open(path).unwrap();
            file.execute_batch("BEGIN IMMEDIATE").unwrap();
            holds.send(()).unwrap();
            thread::sleep(Duration::from_secs(2));
            file.execute_batch("COMMIT").unwrap();
        });
        held.recv().unwrap();
        let empty = BatchMessage {
            message: OtherMessage::new(Role::from(""), "no role").into(),
            links: MessageLinks::default(),
            data_use: Vec::new(),
            replay: ferrmes_types::BatchReplay::Fresh,
        };
        let started = std::time::Instant::now();
        let refused = store.append_batch(&chat, std::slice::from_ref(&empty));
        let answers = store.append_answers(&chat, None, std::slice::from_ref(&empty));
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(matches!(refused, Err(StoreError::NoRole)));
        assert!(matches!(answers, Err(StoreError::NoRole)));
        other.join().unwrap();
        let left = store.messages(&chat).unwrap();
        assert_eq!(left, []);
    }
}
