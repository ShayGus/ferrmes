//! The JSON that the gateway sends about chats, in the form `hermes-gateway-v1`.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{
    ids::{
        AdmissionId, Epoch, Generation, Place, ProfileId, Revision, Sequence, SessionId,
        SubmissionId,
    },
    store::queue::Admission,
    text::WireText,
};

pub(super) const PROTOCOL: &str = "hermes-gateway-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Status {
    Queued,
    Started,
    /// The gateway ended during the turn, so nobody knows what the turn did.
    Unknown,
    Terminal,
}

impl FromSql for Status {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "queued" => Ok(Self::Queued),
            "started" => Ok(Self::Started),
            "unknown" => Ok(Self::Unknown),
            "terminal" => Ok(Self::Terminal),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SessionRef<'a> {
    pub(super) profile_id: &'a ProfileId,
    pub(super) session_id: &'a SessionId,
}

/// The state of a message that the gateway accepted.
#[derive(Serialize)]
pub(super) struct Receipt<'a> {
    admission_id: &'a AdmissionId,
    r#ref: SessionRef<'a>,
    sequence: Place,
    status: Status,
    outcome: Option<&'a str>,
    /// The gateway that accepted the message or started its turn.
    authority_epoch: Option<Epoch>,
    execution_generation: Option<Generation>,
}

impl<'a> Receipt<'a> {
    pub(super) fn new(profile_id: &'a ProfileId, message: &'a Admission) -> Self {
        Self {
            admission_id: &message.id,
            r#ref: SessionRef {
                profile_id,
                session_id: &message.chat,
            },
            sequence: message.place,
            status: message.status,
            outcome: message.outcome.as_deref(),
            authority_epoch: message.epoch,
            execution_generation: message.generation,
        }
    }
}

#[derive(Serialize)]
pub(super) struct ReceiptWithResult<'a> {
    #[serde(flatten)]
    pub(super) receipt: Receipt<'a>,
    /// The `result` and the `usage` of the turn, if it has ended and the client asked for them.
    #[serde(flatten)]
    pub(super) end: Map<String, Value>,
}

/// A message that has no result yet.
#[derive(Serialize)]
pub(super) struct PendingMessage<'a> {
    #[serde(flatten)]
    receipt: Receipt<'a>,
    input_id: &'a SubmissionId,
    text: &'a WireText,
    /// What a client can do with the message.
    controls: &'static [&'static str],
    // This port cannot do these things yet.
    steering: bool,
    client: Option<()>,
    automation: bool,
    display_kind: Option<()>,
    detached_hold: Option<()>,
}

impl<'a> PendingMessage<'a> {
    pub(super) fn new(profile_id: &'a ProfileId, message: &'a Admission) -> Self {
        Self {
            receipt: Receipt::new(profile_id, message),
            input_id: &message.request,
            text: &message.input.text,
            controls: match message.status {
                Status::Queued => &["steer", "replace"],
                Status::Started | Status::Unknown | Status::Terminal => &[],
            },
            steering: false,
            client: None,
            automation: false,
            display_kind: None,
            detached_hold: None,
        }
    }
}

/// What the gateway itself knows about a chat. The client also gets the messages and what the agent says.
#[derive(Serialize)]
pub(super) struct Snapshot<'a> {
    pub(super) running: bool,
    pub(super) authority_epoch: Epoch,
    pub(super) replay_epoch: &'a str,
    pub(super) last_sequence: Sequence,
    pub(super) revision: Revision,
    pub(super) execution_generation: Generation,
    pub(super) pending: Vec<PendingMessage<'a>>,
    pub(super) open_requests: &'a [Value],
}

#[derive(Serialize)]
pub(super) struct Event<'a, P> {
    jsonrpc: &'static str,
    method: &'static str,
    params: EventParams<'a, P>,
}

#[derive(Serialize)]
pub(super) struct EventParams<'a, P> {
    /// The message whose turn made this event.
    #[serde(flatten)]
    pub(super) execution: Option<EventSource<'a>>,
    pub(super) r#type: &'a str,
    pub(super) session_id: &'a SessionId,
    pub(super) payload: &'a P,
    pub(super) replay_epoch: &'a str,
    pub(super) seq: Sequence,
}

impl<'a, P> From<EventParams<'a, P>> for Event<'a, P> {
    fn from(params: EventParams<'a, P>) -> Self {
        Self {
            jsonrpc: "2.0",
            method: "event",
            params,
        }
    }
}

#[derive(Serialize)]
pub(super) struct EventSource<'a> {
    pub(super) authority_epoch: Epoch,
    pub(super) execution_generation: Generation,
    pub(super) admission_id: &'a AdmissionId,
}

/// The payload of `session.info`.
#[derive(Serialize)]
pub(super) struct QueueInfo<'a> {
    pub(super) stored_session_id: &'a SessionId,
    pub(super) pending: Vec<PendingMessage<'a>>,
    pub(super) authority_epoch: Epoch,
    pub(super) desktop_protocol: &'static str,
    pub(super) running: bool,
    pub(super) queue_held: bool,
    pub(super) execution_generation: Generation,
    pub(super) revision: Revision,
}
