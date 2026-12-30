//! The turns in the table of the messages that a gateway accepted (`session_admissions`).
//!
//! A turn that began and has no end was lost: its gateway ended in the middle, and nobody knows what its tools did. The
//! chat takes no other turn until a person knows about it. Hermes: `persistence/sqlite/authority/_admission_store.py`.

use ferrmes_types::{BatchMessage, Json, SessionId, Wtf8, Wtf8Buf};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params};
use sha2::{Digest, Sha256};

use super::local::{WAIT, count};
use crate::{
    Reader, Store, StoreError,
    messages::turn::{Tail, add_note, tail_of},
};

/// The message that a turn answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnInput {
    /// The name that the gateway gave to the message.
    pub admission: String,
    /// The name that the client gave to it.
    pub request: String,
    /// The person who sent it, for example `uid:1000`.
    pub person: String,
    /// The number of this start of a gateway, from [`Store::begin_epoch`].
    pub epoch: i64,
    /// The message with its options, in the form of Hermes.
    pub payload: Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnOutcome {
    Completed,
    Failed,
    Interrupted,
}

impl TurnOutcome {
    const fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }
}

/// A turn that an earlier gateway did not end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LostTurn {
    pub chat: String,
    /// The place of the message in the table.
    pub sequence: i64,
    pub admission: String,
    pub request: String,
    /// The gateway that had the turn.
    pub epoch: i64,
    pub generation: i64,
    pub payload: Json,
}

impl Store {
    /// Ends a lost turn, because a person knows about it now. The message does not run again. Its chat gets the `note`
    /// if its last message still waits for an answer. Returns the number of changes of the chat.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotLost`] if this is no lost turn with this number, or if the file does not work.
    pub fn end_lost_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        admission: &str,
        generation: i64,
        note: &BatchMessage,
    ) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            let mark = tx
                .prepare_cached(
                    "UPDATE session_admissions SET status = 'terminal', outcome = 'interrupted'
                     WHERE admission_id = ? AND target_session_id = ? AND generation = ? AND status = 'unknown'
                     RETURNING transcript_mark",
                )?
                .query_row((admission, chat.as_str(), generation), |row| {
                    row.get::<_, Option<i64>>(0)
                })
                .optional()?
                .ok_or(StoreError::NotLost)?;
            if tail_of(tx, part)?.is_some_and(|tail| is_open(&tail, mark)) {
                add_note(tx, part, note)?;
            }
            count(tx, chat, "runtime_revision")
        })
    }
}

impl Reader {
    /// The lost turns, the oldest first: those of one `chat`, or those of all chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn lost_turns(&self, chat: Option<&SessionId>) -> Result<Vec<LostTurn>, StoreError> {
        self.read(|conn| {
            conn.prepare_cached(
                "SELECT target_session_id, seq, admission_id, request_id, owner_epoch, generation, payload_json
                 FROM session_admissions WHERE status = 'unknown' AND ?1 IN (target_session_id, '') ORDER BY seq",
            )?
            .query_map([chat.map_or("", SessionId::as_str)], |row| Ok(lost_turn(row)))?
            .map(|turn| turn?)
            .collect()
        })
    }
}

fn lost_turn(row: &Row<'_>) -> Result<LostTurn, StoreError> {
    let payload: String = row.get(6)?;
    Ok(LostTurn {
        chat: row.get(0)?,
        sequence: row.get(1)?,
        admission: row.get(2)?,
        request: row.get(3)?,
        epoch: row.get(4)?,
        generation: row.get(5)?,
        payload: Json::parse(&payload)?,
    })
}

/// Notes that a turn began. A turn that this gateway ended before, without an end in the file, gets its outcome
/// `before`: only a turn whose end nobody knows may stop the chat.
pub(super) fn begin(
    tx: &Transaction<'_>,
    chat: &SessionId,
    generation: i64,
    input: &TurnInput,
    before: Option<TurnOutcome>,
) -> Result<(), StoreError> {
    let payload = canonical(&input.payload);
    let lineage: Json = [Json::from(chat.as_str())].into_iter().collect();
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'terminal', outcome = ?
         WHERE target_session_id = ? AND status = 'started' AND owner_epoch = ?",
    )?
    .execute((before.map(TurnOutcome::name), chat.as_str(), input.epoch))?;
    // The high-water mark over all chats: each row after it that this chat gets is from this turn.
    tx.prepare_cached(
        "INSERT OR REPLACE INTO session_admissions (admission_id, request_id, principal_id, target_session_id,
             lineage_json, payload_json, payload_digest, intent, status, owner_epoch, generation, transcript_mark)
         VALUES (:admission, :request, :person, :chat, :lineage, :payload, :digest, 'queue', 'started', :epoch,
             :generation, (SELECT COALESCE(MAX(id), 0) FROM messages))",
    )?
    .execute(named_params! {
        ":admission": input.admission,
        ":request": input.request,
        ":person": input.person,
        ":chat": chat.as_str(),
        ":lineage": lineage.as_str(),
        ":payload": for_cell(&payload),
        ":digest": digest(chat, &payload),
        ":epoch": input.epoch,
        ":generation": generation,
    })?;
    Ok(())
}

pub(super) fn end(
    tx: &Transaction<'_>,
    admission: &str,
    outcome: TurnOutcome,
) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'terminal', outcome = ? WHERE admission_id = ? AND status = 'started'",
    )?
    .execute((outcome.name(), admission))?;
    Ok(())
}

/// The turns of the gateways before the one of `epoch` are lost. Hermes: `recover_session_inputs`.
pub(super) fn find_lost(tx: &Transaction<'_>, epoch: i64) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE session_admissions SET status = 'unknown' WHERE status = 'started' AND owner_epoch != ?",
    )?
    .execute([epoch])?;
    Ok(())
}

pub(super) fn has_lost(conn: &Connection, chat: &SessionId) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM session_admissions WHERE target_session_id = ? AND status = 'unknown'",
    )?
    .exists([chat.as_str()])
}

/// Whether the next message would go on with the lost turn, because the chat ends in the middle of it. `mark` is the
/// last row before the turn. Hermes: `needs_discard_boundary` in `session_rules/turns.py`.
fn is_open(tail: &Tail, mark: Option<i64>) -> bool {
    let is_older = mark.is_some_and(|mark| tail.id <= mark);
    let is_open = match tail.role.as_str() {
        "user" => true,
        // Without a mark, nobody knows whether the result is from this turn.
        "tool" => mark.is_some(),
        "assistant" => tail.has_calls,
        _ => false,
    };
    is_open && !is_older
}

/// What makes two messages with the same name the same message. Hermes: `admission_fingerprint` in
/// `persistence/authority/vocabulary.py`.
fn digest(chat: &SessionId, payload: &Wtf8) -> String {
    let mut text = Wtf8Buf::from(r#"{"payload":{"input":"#);
    text.push_wtf8(payload);
    text.push_str(r#","intent":"queue"},"target":"#);
    push_canonical(&mut text, &chat.as_str().into());
    text.push_str("}");
    base16ct::lower::encode_string(&Sha256::digest(text.as_bytes()))
}

/// The text of a cell cannot have half of a surrogate pair, so Python writes only ASCII then.
/// Hermes: `_sqlite_payload_json` in `persistence/sqlite/authority/_runtime.py`.
fn for_cell(payload: &Wtf8) -> String {
    let escaped = |unit: u16| {
        let letter = char::from_u32(unit.into()).filter(|letter| matches!(letter, ' '..='~'));
        letter.map_or_else(|| format!("\\u{unit:04x}"), String::from)
    };
    payload.as_str().map_or_else(
        |_| payload.encode_wide().map(escaped).collect(),
        str::to_owned,
    )
}

/// `json.dumps(json, ensure_ascii=False, sort_keys=True, separators=(",", ":"))`.
fn canonical(json: &Json) -> Wtf8Buf {
    let mut text = Wtf8Buf::new();
    push_canonical(&mut text, json);
    text
}

fn push_canonical(text: &mut Wtf8Buf, json: &Json) {
    if let Some(members) = json.to_object() {
        let mut members: Vec<_> = members.iter().collect();
        members.sort_by_key(|(name, _)| *name);
        text.push_str("{");
        for (place, (name, value)) in members.into_iter().enumerate() {
            text.push_str(if place == 0 { "" } else { "," });
            push_canonical(text, &name.into());
            text.push_str(":");
            push_canonical(text, value);
        }
        text.push_str("}");
    } else if let Some(items) = json.to_items() {
        text.push_str("[");
        for (place, item) in items.iter().enumerate() {
            text.push_str(if place == 0 { "" } else { "," });
            push_canonical(text, item);
        }
        text.push_str("]");
    } else if let Some(words) = json.to_text() {
        text.push_str("\"");
        for point in words.code_points() {
            match point.to_char() {
                Some(letter) if letter < ' ' || matches!(letter, '"' | '\\') => {
                    let quoted = Json::from(&*letter.encode_utf8(&mut [0; 4]));
                    let quoted = quoted.as_str();
                    text.push_str(&quoted[1..quoted.len() - 1]);
                }
                _ => text.push(point),
            }
        }
        text.push_str("\"");
    } else {
        text.push_str(json.as_str());
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{
        AssistantMessage, MessageLinks, NewMessage, NewSession, Source, ToolMessage, UserMessage,
    };
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::StoreOptions;

    fn store_with_chat() -> (TempDir, Store, SessionId) {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let chat = SessionId::new("local-1").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        (home, store, chat)
    }

    fn input(number: u32, epoch: i64) -> TurnInput {
        TurnInput {
            admission: format!("admission-{number}"),
            request: format!("request-{number}"),
            person: "uid:1000".to_owned(),
            epoch,
            payload: Json::from(json!({"text": format!("Task {number}")})),
        }
    }

    fn row(message: impl Into<NewMessage>) -> BatchMessage {
        BatchMessage {
            message: message.into(),
            links: MessageLinks::default(),
            data_use: Vec::new(),
            replay: ferrmes_types::BatchReplay::Fresh,
        }
    }

    fn note() -> BatchMessage {
        row(AssistantMessage::new("This turn did not complete."))
    }

    fn lost(store: &Store) -> Vec<(String, i64, i64)> {
        let turns = store.reader().unwrap().lost_turns(None).unwrap();
        let parts = |turn: LostTurn| (turn.admission, turn.epoch, turn.generation);
        turns.into_iter().map(parts).collect()
    }

    /// Finding 7 of the check of the joined agent: a turn that a kill ended stops its chat. The steps are those of
    /// `tests/gateway/test_authority_unknown_resolution.py` in Hermes.
    #[test]
    fn a_turn_without_an_end_stops_its_chat_until_a_person_discards_it() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        let begun = store.start_turn(&chat, &chat, &input(1, epoch), None);
        assert_eq!(begun.unwrap(), 1);
        assert_eq!(lost(&store), [], "the turn runs");

        let epoch = store.begin_epoch("owner-2").unwrap();
        assert_eq!(lost(&store), [("admission-1".to_owned(), 1, 1)]);
        let refused = store.start_turn(&chat, &chat, &input(2, epoch), None);
        assert!(matches!(refused, Err(StoreError::LostTurn)), "{refused:?}");

        let stale = store.end_lost_turn(&chat, &chat, "admission-1", 2, &note());
        assert!(matches!(stale, Err(StoreError::NotLost)), "{stale:?}");
        let revision = store.end_lost_turn(&chat, &chat, "admission-1", 1, &note());
        assert_eq!(revision.unwrap(), 1);
        assert_eq!(lost(&store), []);
        let again = store.end_lost_turn(&chat, &chat, "admission-1", 1, &note());
        assert!(matches!(again, Err(StoreError::NotLost)), "{again:?}");
        let begun = store.start_turn(&chat, &chat, &input(2, epoch), None);
        assert_eq!(begun.unwrap(), 2);
    }

    /// The same finding: only a turn whose end nobody knows may stop the chat.
    #[test]
    fn a_turn_that_ended_is_not_lost() {
        let (_home, mut store, chat) = store_with_chat();
        let epoch = store.begin_epoch("owner-1").unwrap();
        for number in 1..=2 {
            let begun = store.start_turn(&chat, &chat, &input(number, epoch), None);
            assert_eq!(begun.unwrap(), i64::from(number));
            let end = (&*format!("admission-{number}"), TurnOutcome::Completed);
            store.end_turn(&chat, &chat, end, None).unwrap();
        }
        // The file did not take the end of the third turn, but the gateway went on.
        for (number, before) in [(3, None), (4, Some(TurnOutcome::Failed))] {
            let begun = store.start_turn(&chat, &chat, &input(number, epoch), before);
            assert_eq!(begun.unwrap(), i64::from(number));
        }
        store.begin_epoch("owner-2").unwrap();
        assert_eq!(lost(&store), [("admission-4".to_owned(), 1, 4)]);
        let outcomes: Vec<Option<String>> = store
            .read(|conn| {
                let mut query =
                    conn.prepare("SELECT outcome FROM session_admissions ORDER BY seq")?;
                let rows = query.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap();
        let outcomes: Vec<_> = outcomes.iter().map(Option::as_deref).collect();
        assert_eq!(
            outcomes,
            [Some("completed"), Some("completed"), Some("failed"), None]
        );
    }

    /// The same finding: the next question must not become a part of the lost one. The rules are those of
    /// `needs_discard_boundary` in Hermes. An older Hermes wrote no mark.
    #[test]
    fn a_discarded_turn_gets_a_note_only_if_it_is_open() {
        let asked = || row(UserMessage::new("Delete the old logs"));
        let said = |text: &str| row(AssistantMessage::new(text));
        let call = json!({"id": "call_1", "type": "function",
            "function": {"name": "terminal", "arguments": r#"{"command": "ls"}"#}});
        let called = || {
            row(AssistantMessage {
                tool_calls: vec![call.clone().into()],
                ..AssistantMessage::new("")
            })
        };
        let result = || {
            row(ToolMessage {
                call_id: Some("call_1".into()),
                ..ToolMessage::new("a.log")
            })
        };
        for (name, before, during, has_mark, gets_note) in [
            ("question", vec![], vec![asked()], true, true),
            ("call", vec![], vec![asked(), called()], true, true),
            (
                "result",
                vec![],
                vec![asked(), called(), result()],
                true,
                true,
            ),
            ("answer", vec![], vec![asked(), said("Done")], true, false),
            ("nothing", vec![asked()], vec![], true, false),
            ("question, no mark", vec![], vec![asked()], false, true),
            (
                "result, no mark",
                vec![],
                vec![asked(), called(), result()],
                false,
                false,
            ),
        ] {
            let (_home, mut store, chat) = store_with_chat();
            store.append_batch(&chat, &before).unwrap();
            let epoch = store.begin_epoch("owner-1").unwrap();
            store
                .start_turn(&chat, &chat, &input(1, epoch), None)
                .unwrap();
            store.append_batch(&chat, &during).unwrap();
            if !has_mark {
                let forget = "UPDATE session_admissions SET transcript_mark = NULL";
                store
                    .write_for(WAIT, |tx| Ok(tx.execute(forget, [])?))
                    .unwrap();
            }
            store.begin_epoch("owner-2").unwrap();
            store
                .end_lost_turn(&chat, &chat, "admission-1", 1, &note())
                .unwrap();
            let messages = store.reader().unwrap().active_messages(&chat).unwrap();
            let number = messages.unwrap().len();
            let expected = before.len() + during.len() + usize::from(gets_note);
            assert_eq!(number, expected, "{name}");
        }
    }

    /// The rows have the form of Hermes v1.0.8. The texts are what its `_sqlite_payload_json` and
    /// `admission_fingerprint` gave for these messages.
    #[test]
    fn a_message_has_the_form_of_hermes() {
        let chat = SessionId::new("local-1").unwrap();
        for (message, cell, mark) in [
            (
                r#"{"text": "Read notes.txt, then say \"done\"\n\u05e9\u05dc\u05d5\u05dd \ud83d\ude00\u007f\u0001",
                    "finite": true, "cli_turn_v1": {"clarify_batch": true, "api_text": "Voice: read"}}"#,
                "{\"cli_turn_v1\":{\"api_text\":\"Voice: read\",\"clarify_batch\":true},\"finite\":true,\
                 \"text\":\"Read notes.txt, then say \\\"done\\\"\\nשלום 😀\u{7f}\\u0001\"}",
                "a1b63f20634dc459a5bfac94ffda00c6e2edabda3f3d9c7cc4aa3bce7b3887da",
            ),
            (
                r#"{"text": "half \ud83d of \ud83d\ude00 one"}"#,
                r#"{"text":"half \ud83d of \ud83d\ude00 one"}"#,
                "39819021d6baf888ed378650d8f0cee6ed812ca0a74d48e875178fe7a0deedd9",
            ),
        ] {
            let payload = canonical(&Json::parse(message).unwrap());
            assert_eq!(for_cell(&payload), cell);
            assert_eq!(digest(&chat, &payload), mark);
        }
    }
}
