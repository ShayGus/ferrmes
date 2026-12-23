//! The JSON that the gateway sends about chats, in the form `hermes-gateway-v1`.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    ids::{
        AdmissionId, Epoch, Generation, InstanceId, Place, ProfileId, Revision, Sequence,
        SessionId, SubmissionId, SubscriptionId,
    },
    store::queue::Admission,
    text::WireText,
    usage::TokenUsage,
};

pub(super) const PROTOCOL: &str = "hermes-gateway-v1";

/// What kind of `hermes` command made the chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Source {
    /// A chat that a person types in.
    #[default]
    Cli,
    /// One question from the command line.
    Oneshot,
}

impl Source {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Oneshot => "oneshot",
        }
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Completed,
    Failed,
    Interrupted,
}

impl Outcome {
    /// The name in the file and in a receipt.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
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

/// All that a client needs to show a chat.
#[derive(Serialize)]
pub(super) struct Snapshot<'a> {
    pub(super) session_id: &'a SessionId,
    pub(super) stored_session_id: &'a SessionId,
    pub(super) subscription_id: SubscriptionId,
    pub(super) messages: &'a [Value],
    pub(super) message_count: usize,
    pub(super) running: bool,
    pub(super) authority_epoch: Epoch,
    pub(super) replay_epoch: &'a str,
    pub(super) last_sequence: Sequence,
    pub(super) revision: Revision,
    pub(super) execution_generation: Generation,
    pub(super) pending: Vec<PendingMessage<'a>>,
    // This port has no tools that ask the person or that make a list, and no way to hold the messages.
    pub(super) prompts: [(); 0],
    pub(super) open_requests: [(); 0],
    pub(super) pending_connection: Option<()>,
    pub(super) todo_state: Option<()>,
    pub(super) queue_held: bool,
    pub(super) info: SnapshotInfo<'a>,
}

#[derive(Serialize)]
pub(super) struct SnapshotInfo<'a> {
    pub(super) model: Option<&'a str>,
    pub(super) provider: Option<&'a str>,
    pub(super) source: &'a str,
    pub(super) profile_id: &'a ProfileId,
    pub(super) profile_name: &'a str,
    pub(super) desktop_protocol: &'static str,
    pub(super) cwd: Option<&'a str>,
    /// Seconds from 1970 to the start of the chat.
    pub(super) started_at: f64,
}

/// The answer to `session.interrupt`.
#[derive(Serialize)]
pub(super) struct ExecutionHandle<'a> {
    pub(super) r#ref: SessionRef<'a>,
    pub(super) instance_id: &'a InstanceId,
    pub(super) authority_epoch: Epoch,
    pub(super) revision: Revision,
    pub(super) execution_generation: Generation,
    pub(super) execution_state: &'static str,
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
    pub(super) r#type: &'static str,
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

/// The payload of `message.start`.
#[derive(Serialize)]
pub(super) struct TurnStart<'a> {
    pub(super) turn_id: &'a str,
}

/// The payload of `message.delta`.
#[derive(Serialize)]
pub(super) struct TextDelta<'a> {
    pub(super) text: &'a str,
    pub(super) turn_id: &'a str,
    /// The number of tool calls before this text. This port has no tools.
    pub(super) segment: u32,
    /// The length of the text before this part, in UTF-16 units.
    pub(super) offset: usize,
}

/// The payload of `status.update`.
#[derive(Serialize)]
pub(super) struct Notice<'a> {
    pub(super) kind: &'static str,
    pub(super) text: &'a str,
}

/// The payload of `message.complete`.
#[derive(Serialize)]
pub(super) struct TurnComplete<'a> {
    pub(super) text: &'a str,
    pub(super) content: &'a str,
    pub(super) admission_id: &'a AdmissionId,
    /// The text of [`Outcome`], but Hermes says `cancelled` here for a turn that was interrupted.
    pub(super) outcome: &'static str,
    pub(super) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) failure_reason: Option<&'static str>,
    pub(super) usage: StatusBar<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) persisted_turn: Option<Value>,
}

/// Token counts with the names that Hermes uses.
#[derive(Serialize)]
#[expect(
    clippy::struct_field_names,
    reason = "these are the names that Hermes uses"
)]
pub(super) struct Usage {
    /// The tokens of the question that the model server did not read from or write to its cache.
    pub(super) input_tokens: u64,
    pub(super) cache_read_tokens: u64,
    pub(super) cache_write_tokens: u64,
    pub(super) prompt_tokens: u64,
    pub(super) output_tokens: u64,
    pub(super) completion_tokens: u64,
    pub(super) reasoning_tokens: u64,
    pub(super) total_tokens: u64,
}

impl From<TokenUsage> for Usage {
    fn from(usage: TokenUsage) -> Self {
        Self {
            input_tokens: usage.input(),
            cache_read_tokens: usage.cache_read_tokens,
            cache_write_tokens: usage.cache_write_tokens,
            prompt_tokens: usage.prompt_tokens,
            output_tokens: usage.completion_tokens,
            completion_tokens: usage.completion_tokens,
            reasoning_tokens: usage.reasoning_tokens,
            total_tokens: usage.total(),
        }
    }
}

/// What a chat used from its start: the answer to `session.stats`.
#[derive(Serialize)]
pub(super) struct SessionUsage<'a> {
    #[serde(flatten)]
    pub(super) tokens: Usage,
    pub(super) api_calls: u64,
    pub(super) last_prompt_tokens: u64,
    pub(super) context_tokens: u64,
    pub(super) context_length: Option<u64>,
    pub(super) config_context_length: Option<u64>,
    pub(super) context_source: Option<&'static str>,
    /// This port does not make a long chat shorter.
    pub(super) compression_count: u32,
    pub(super) avg_latency_s: Option<f64>,
    pub(super) tokens_per_s: Option<f64>,
    pub(super) last_turn_tokens: u64,
    /// This port does not read the limits that a model server sends with its answers.
    pub(super) rate_limit: Option<()>,
    /// This port has no other agents.
    pub(super) active_subagents: u32,
    pub(super) model: &'a str,
    pub(super) provider: &'a str,
    /// This port has no second model for a model that does not work.
    pub(super) fallback_model: Option<&'a str>,
}

/// The payload of `session.usage`. Hermes sends the numbers in two forms, because its clients read
/// different ones.
#[derive(Serialize)]
pub(super) struct UsageUpdate<'a> {
    pub(super) usage: StatusBar<'a>,
    #[serde(flatten)]
    pub(super) stats: SessionUsage<'a>,
}

/// The numbers for the status bar of a client.
#[derive(Serialize)]
pub(super) struct StatusBar<'a> {
    pub(super) model: &'a str,
    pub(super) input: u64,
    pub(super) output: u64,
    pub(super) reasoning: u64,
    pub(super) prompt: u64,
    pub(super) completion: u64,
    pub(super) total: u64,
    pub(super) calls: u64,
    #[serde(flatten)]
    pub(super) context: Option<ContextBar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) compressions: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cache_hit_pct: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) avg_latency_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) avg_tps: Option<f64>,
    pub(super) active_subagents: u32,
}

/// How full the chat is.
#[derive(Serialize)]
#[expect(
    clippy::struct_field_names,
    reason = "these are the names that Hermes uses"
)]
pub(super) struct ContextBar {
    pub(super) context_used: u64,
    pub(super) context_max: u64,
    pub(super) context_percent: u64,
    pub(super) context_source: &'static str,
    pub(super) context_estimated: bool,
}
