//! The messages that the gateway accepted. Each one waits, then has its turn, and then has a result.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{StoreError, chats, meta, set_meta, transcript};
use crate::gateway::{
    agent::TurnEnd,
    ids::{
        AdmissionId, Epoch, Generation, Place, PrincipalId, RowId, SessionId, SubmissionId,
        random_hex,
    },
    rpc::Refusal,
    text::WireText,
    wire::Status,
};

/// How many messages can wait in one chat.
const LONGEST_QUEUE: u32 = 32;
const RESULT: &str = "gateway.admission.result.v1.";
/// The mark of a result that has the last text only one time. It names the message without its text.
const STORED: &str = "_stored";

/// A message that the gateway accepted.
#[derive(Clone)]
pub(in crate::gateway) struct Admission {
    pub(in crate::gateway) id: AdmissionId,
    pub(in crate::gateway) chat: SessionId,
    pub(in crate::gateway) place: Place,
    pub(in crate::gateway) request: SubmissionId,
    pub(in crate::gateway) input: Input,
    pub(in crate::gateway) status: Status,
    pub(in crate::gateway) outcome: Option<String>,
    pub(in crate::gateway) epoch: Option<Epoch>,
    pub(in crate::gateway) generation: Option<Generation>,
}

/// What a client sent as a message. A message that is sent again must say the same.
///
/// The fields are in the order of their names, because the check sum of Hermes needs this order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::gateway) struct Input {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway) cli_turn_v1: Option<CliTurn>,
    /// Whether the client goes away after the answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway) finite: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(in crate::gateway) hermes_launched: bool,
    /// What the person wrote.
    #[serde(serialize_with = "WireText::serialize_exactly")]
    pub(in crate::gateway) text: WireText,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(in crate::gateway) unattended: bool,
}

/// What only the `hermes` command says about a message.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::gateway) struct CliTurn {
    /// What the model gets, if it is not the text of the person.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "WireText::serialize_optional_exactly"
    )]
    pub(in crate::gateway) api_text: Option<WireText>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(in crate::gateway) clarify_batch: bool,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls it with a reference"
)]
fn is_false(value: &bool) -> bool {
    !value
}

impl Input {
    /// The check sum of Hermes for a message in a chat.
    fn digest(&self, chat: &SessionId) -> serde_json::Result<String> {
        let request = Request {
            payload: Payload {
                input: self,
                intent: "queue",
            },
            target: chat,
        };
        let text = WireText::bytes_of(&serde_json::to_string(&request)?);
        Ok(base16ct::lower::encode_string(&Sha256::digest(text)))
    }
}

#[derive(Serialize)]
struct Request<'a> {
    payload: Payload<'a>,
    target: &'a SessionId,
}

#[derive(Serialize)]
struct Payload<'a> {
    input: &'a Input,
    intent: &'static str,
}

impl Admission {
    const COLUMNS: &str =
        "admission_id, target_session_id, seq, request_id, payload_json, status, outcome,
        owner_epoch, generation";

    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        let input: String = row.get(4)?;
        Ok(Self {
            id: row.get(0)?,
            chat: row.get(1)?,
            place: row.get(2)?,
            request: row.get(3)?,
            input: serde_json::from_str(&input).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    error.into(),
                )
            })?,
            status: row.get(5)?,
            outcome: row.get(6)?,
            epoch: row.get(7)?,
            generation: row.get(8)?,
        })
    }
}

/// The message of a chat with this name.
pub(in crate::gateway) fn find(
    base: &Connection,
    chat: &SessionId,
    id: &AdmissionId,
) -> Result<Admission, Refusal> {
    base.prepare_cached(&format!(
        "SELECT {} FROM session_admissions WHERE admission_id = ? AND target_session_id = ?",
        Admission::COLUMNS
    ))?
    .query_row(params![id, chat], Admission::read)
    .optional()?
    .ok_or(Refusal::NotFound)
}

/// The messages of a chat that have no result yet.
pub(in crate::gateway) fn open_messages(
    base: &Connection,
    chat: &SessionId,
) -> rusqlite::Result<Vec<Admission>> {
    base.prepare_cached(&format!(
        "SELECT {} FROM session_admissions
         WHERE target_session_id = ? AND status IN ('queued', 'started', 'unknown') ORDER BY seq",
        Admission::COLUMNS
    ))?
    .query_map([chat], Admission::read)?
    .collect()
}

/// The chats with messages that wait.
pub(in crate::gateway) fn chats_with_work(base: &Connection) -> Result<Vec<SessionId>, StoreError> {
    let mut chats = base.prepare(
        "SELECT target_session_id FROM session_admissions WHERE status = 'queued'
         GROUP BY target_session_id ORDER BY MIN(seq)",
    )?;
    let chats = chats.query_map([], |row| row.get(0))?;
    Ok(chats.collect::<Result<_, _>>()?)
}

/// Accepts a message. The same message a second time gives the first one. Returns whether it is new.
pub(in crate::gateway) fn admit(
    change: &Transaction<'_>,
    epoch: Epoch,
    principal: &PrincipalId,
    chat: &SessionId,
    request: &SubmissionId,
    input: &Input,
) -> Result<(Admission, bool), Refusal> {
    let digest = input.digest(chat)?;
    let known: Option<(AdmissionId, String)> = change
        .query_row(
            "SELECT admission_id, payload_digest FROM session_admissions
             WHERE principal_id = ? AND target_session_id = ? AND request_id = ?",
            params![principal, chat, request],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((id, known_digest)) = known {
        if known_digest != digest {
            return Err(Refusal::AdmissionConflict);
        }
        return Ok((find(change, chat, &id)?, false));
    }
    let waiting: u32 = change.query_row(
        "SELECT COUNT(*) FROM session_admissions WHERE target_session_id = ? AND status = 'queued'",
        [chat],
        |row| row.get(0),
    )?;
    if waiting >= LONGEST_QUEUE {
        return Err(Refusal::QueueFull);
    }
    let id = AdmissionId::from(random_hex());
    change.execute(
        "INSERT INTO session_admissions (admission_id, request_id, principal_id, target_session_id,
             lineage_json, payload_json, payload_digest, intent, status, owner_epoch)
         VALUES (:id, :request, :principal, :chat, :lineage, :input, :digest, 'queue', 'queued', :epoch)",
        named_params! {
            ":id": id, ":request": request, ":principal": principal, ":chat": chat,
            ":lineage": serde_json::to_string(&[chat])?, ":input": serde_json::to_string(input)?,
            ":digest": digest, ":epoch": epoch,
        },
    )?;
    Ok((find(change, chat, &id)?, true))
}

/// Starts the turn of the oldest message that waits. Returns `None` if no message waits or a turn runs.
pub(in crate::gateway) fn claim(
    change: &Transaction<'_>,
    epoch: Epoch,
    chat: &SessionId,
) -> Result<Option<Admission>, Refusal> {
    let open = open_messages(change, chat)?;
    if open.iter().any(|message| message.status == Status::Unknown) {
        return Err(Refusal::UnknownExecution);
    }
    if open.iter().any(|message| message.status == Status::Started) {
        return Ok(None);
    }
    let Some(first) = open.into_iter().next() else {
        return Ok(None);
    };
    let generation: Generation = change.query_row(
        "UPDATE sessions SET runtime_generation = runtime_generation + 1 WHERE id = ?
         RETURNING runtime_generation",
        [chat],
        |row| row.get(0),
    )?;
    change.execute(
        "UPDATE session_admissions
         SET status = 'started', owner_epoch = ?, generation = ?, transcript_mark = ?
         WHERE admission_id = ?",
        params![
            epoch,
            generation,
            transcript::highest_row(change)?,
            first.id
        ],
    )?;
    Ok(Some(find(change, chat, &first.id)?))
}

/// Ends the turn of a message. `now` is in seconds from 1970.
pub(in crate::gateway) fn settle(
    change: &Transaction<'_>,
    message: &Admission,
    turn: &TurnEnd,
    now: f64,
) -> Result<(), StoreError> {
    if let Some(notice) = &turn.notice {
        let chat = chats::transcript(change, &message.chat)?;
        let mark = transcript_mark(change, &message.id)?;
        transcript::close_turn(change, &chat, notice, turn.card.as_ref(), mark, now)?;
    }
    set_meta(
        change,
        &format!("{RESULT}{}", message.id),
        &serde_json::to_string(&without_second_reply(turn.result.clone()))?,
    )?;
    end(change, message, &turn.outcome)?;
    Ok(())
}

/// The highest message of all chats when the turn began.
fn transcript_mark(base: &Connection, id: &AdmissionId) -> rusqlite::Result<Option<RowId>> {
    base.query_row(
        "SELECT transcript_mark FROM session_admissions WHERE admission_id = ?",
        [id],
        |row| row.get(0),
    )
}

fn end(change: &Transaction<'_>, message: &Admission, outcome: &str) -> rusqlite::Result<()> {
    change.execute(
        "UPDATE session_admissions SET status = 'terminal', outcome = ? WHERE admission_id = ?",
        params![outcome, message.id],
    )?;
    chats::count_change(change, &message.chat)
}

/// The turn of a message ended, but its result is lost. The person decides what happens with it.
pub(in crate::gateway) fn lose(
    change: &Transaction<'_>,
    message: &Admission,
) -> Result<(), StoreError> {
    change.execute(
        "UPDATE session_admissions SET status = 'unknown' WHERE admission_id = ? AND status = 'started'",
        [&message.id],
    )?;
    chats::count_change(change, &message.chat)?;
    Ok(())
}

/// Nobody knows what a turn did when its gateway is gone.
pub(super) fn give_up_lost_turns(change: &Transaction<'_>, now: Epoch) -> rusqlite::Result<()> {
    change.execute(
        "UPDATE worker_executions SET status = 'unknown'
         WHERE status IN ('registered', 'running') AND owner_epoch != ?",
        [now],
    )?;
    change.execute(
        "UPDATE session_admissions SET outcome = 'interrupted'
         WHERE status = 'terminal' AND outcome = 'steering' AND owner_epoch != ?",
        [now],
    )?;
    change.execute(
        "UPDATE session_admissions SET status = 'unknown' WHERE status = 'started' AND owner_epoch != ?",
        [now],
    )?;
    Ok(())
}

/// The person knows that a turn is lost, and the chat goes on without it.
pub(in crate::gateway) fn resolve_lost_turn(
    change: &Transaction<'_>,
    chat: &SessionId,
    id: &AdmissionId,
    generation: Generation,
    now: f64,
) -> Result<Admission, Refusal> {
    // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    const LOST: &str = "This turn did not complete. Some actions may already have run; verify their effects \
        before resending.";
    let message = find(change, chat, id)?;
    if message.generation != Some(generation) {
        return Err(Refusal::StaleGeneration);
    }
    match message.status {
        Status::Unknown => {}
        Status::Terminal if message.outcome.as_deref() == Some("interrupted") => {
            return Ok(message);
        }
        _ => return Err(Refusal::StaleGeneration),
    }
    let transcript = chats::transcript(change, chat)?;
    if transcript::open_end(change, &transcript, transcript_mark(change, id)?)? {
        transcript::add_notice(change, &transcript, LOST, None, now)?;
    }
    end(change, &message, "interrupted")?;
    find(change, chat, id)
}

/// The result of a turn as [`settle`] got it.
pub(in crate::gateway) fn result(
    base: &Connection,
    id: &AdmissionId,
) -> Result<Option<Value>, StoreError> {
    let Some(stored) = meta(base, &format!("{RESULT}{id}"))? else {
        return Ok(None);
    };
    let mut stored: Value = serde_json::from_str(&stored)?;
    let mark = stored
        .as_object_mut()
        .and_then(|stored| stored.remove(STORED));
    if let Some(place) = mark.and_then(|mark| mark["reply_ref"].as_u64()) {
        let reply = stored["result"]["final_response"].clone();
        let message = usize::try_from(place)
            .ok()
            .and_then(|place| stored["result"]["messages"].get_mut(place));
        if let Some(message) = message {
            message["content"] = reply;
        }
    }
    Ok(Some(stored))
}

/// The last message often has the same text as the answer. The file keeps the text one time.
fn without_second_reply(mut stored: Value) -> Value {
    let reply = stored["result"]["final_response"].clone();
    let messages = stored["result"]["messages"].as_array_mut();
    let last = messages.and_then(|messages| {
        let mut messages = messages.iter_mut().enumerate().rev();
        messages.find(|(_, message)| message["role"] == "assistant")
    });
    if let Some((place, message)) = last
        && reply != ""
        && message["content"] == reply
    {
        message["content"] = Value::Null;
        stored[STORED] = json!({"v": 1, "reply_ref": place});
    }
    stored
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check sum comes from a `state.db` of Hermes v1.0.8.
    #[test]
    fn the_check_sum_is_that_of_hermes() {
        let input: Input = serde_json::from_str(r#"{"text":"Hello 1"}"#).unwrap();
        let chat = SessionId::from(
            "local-f8c527961a00f538d7f19738b1971c35751f18fce1e3c90ba3ff6a09da35bf01".to_owned(),
        );
        assert_eq!(
            input.digest(&chat).unwrap(),
            "f2c1143d752769ccfdae62ef39148d41f0b70d2e228bb528da80a824b6860a9c"
        );
    }
}
