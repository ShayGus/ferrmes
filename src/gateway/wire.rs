//! The JSON that the gateway sends about chats, in the form `hermes-gateway-v1`.

use serde::{Deserialize, Serialize};

use super::{
    ids::{
        AdmissionId, Generation, InstanceId, ProfileId, Revision, Sequence, SessionId,
        SubmissionId, SubscriptionId,
    },
    llm::{Message, TokenUsage},
    text::WireText,
};

pub(super) const PROTOCOL: &str = "hermes-gateway-v1";
/// Hermes adds one each time that a gateway opens the database. This port has no database.
pub(super) const AUTHORITY_EPOCH: u32 = 1;

/// What kind of `hermes` command made the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Source {
    /// A chat that a person types in.
    Cli,
    /// One question from the command line.
    Oneshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Status {
    Queued,
    Started,
    Terminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outcome {
    Completed,
    Failed,
    Cancelled,
}

#[derive(Serialize)]
pub(super) struct SessionRef<'a> {
    pub(super) profile_id: &'a ProfileId,
    pub(super) session_id: &'a SessionId,
}

/// The state of a message that the gateway accepted.
#[derive(Serialize)]
pub(super) struct Receipt<'a> {
    pub(super) admission_id: &'a AdmissionId,
    pub(super) r#ref: SessionRef<'a>,
    /// The place of the message in the chat. The first message has 1.
    pub(super) sequence: usize,
    pub(super) status: Status,
    pub(super) outcome: Option<Outcome>,
    pub(super) authority_epoch: u32,
    pub(super) execution_generation: Option<Generation>,
}

#[derive(Serialize)]
pub(super) struct ReceiptWithResult<'a> {
    #[serde(flatten)]
    pub(super) receipt: Receipt<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) result: Option<TurnResult<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) usage: Option<Usage>,
}

/// A message that waits for its turn or has its turn now.
#[derive(Serialize)]
pub(super) struct PendingMessage<'a> {
    #[serde(flatten)]
    pub(super) receipt: Receipt<'a>,
    pub(super) input_id: &'a SubmissionId,
    pub(super) text: &'a WireText,
}

/// All that a client needs to show a chat.
#[derive(Serialize)]
pub(super) struct Snapshot<'a> {
    pub(super) session_id: &'a SessionId,
    pub(super) stored_session_id: &'a SessionId,
    pub(super) subscription_id: SubscriptionId,
    pub(super) messages: &'a [Message],
    pub(super) message_count: usize,
    pub(super) running: bool,
    pub(super) authority_epoch: u32,
    pub(super) replay_epoch: &'a str,
    pub(super) last_sequence: Sequence,
    pub(super) revision: Revision,
    pub(super) execution_generation: Generation,
    pub(super) pending: Vec<PendingMessage<'a>>,
    /// Questions from tools to the person. This port has no tools.
    pub(super) prompts: [(); 0],
    pub(super) info: SnapshotInfo<'a>,
}

#[derive(Serialize)]
pub(super) struct SnapshotInfo<'a> {
    pub(super) model: Option<&'a str>,
    pub(super) provider: Option<&'a str>,
    pub(super) source: Source,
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
    pub(super) authority_epoch: u32,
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
    pub(super) authority_epoch: u32,
    pub(super) execution_generation: Generation,
    pub(super) admission_id: &'a AdmissionId,
}

/// The payload of `session.info`.
#[derive(Serialize)]
pub(super) struct QueueInfo<'a> {
    pub(super) stored_session_id: &'a SessionId,
    pub(super) pending: Vec<PendingMessage<'a>>,
    pub(super) authority_epoch: u32,
    pub(super) desktop_protocol: &'static str,
    pub(super) running: bool,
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
    pub(super) outcome: Outcome,
    pub(super) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) failure_reason: Option<&'static str>,
}

/// Token counts with the names that Hermes uses.
#[derive(Serialize)]
#[expect(
    clippy::struct_field_names,
    reason = "these are the names that Hermes uses"
)]
pub(super) struct Usage {
    /// The tokens of the question that the model server did not find in its cache.
    input_tokens: u64,
    cache_read_tokens: u64,
    prompt_tokens: u64,
    output_tokens: u64,
    completion_tokens: u64,
    reasoning_tokens: u64,
    total_tokens: u64,
}

impl From<TokenUsage> for Usage {
    fn from(usage: TokenUsage) -> Self {
        let cached = usage.prompt_tokens_details.cached_tokens;
        Self {
            input_tokens: usage.prompt_tokens.saturating_sub(cached),
            cache_read_tokens: cached,
            prompt_tokens: usage.prompt_tokens,
            output_tokens: usage.completion_tokens,
            completion_tokens: usage.completion_tokens,
            reasoning_tokens: usage.completion_tokens_details.reasoning_tokens,
            total_tokens: usage.total(),
        }
    }
}

/// The tokens of a chat from its start: the payload of `session.usage` and the answer to `session.stats`.
#[derive(Serialize)]
pub(super) struct SessionUsage<'a> {
    #[serde(flatten)]
    pub(super) tokens: Usage,
    pub(super) api_calls: u64,
    pub(super) last_prompt_tokens: u64,
    pub(super) context_tokens: u64,
    pub(super) context_length: Option<u64>,
    pub(super) model: Option<&'a str>,
    pub(super) provider: Option<&'a str>,
}

/// The result of one turn. The `hermes` command makes its output and its exit code from it.
#[derive(Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "this is the form that Hermes sends"
)]
pub(super) struct TurnResult<'a> {
    pub(super) final_response: &'a str,
    pub(super) completed: bool,
    pub(super) failed: bool,
    pub(super) partial: bool,
    pub(super) interrupted: bool,
    pub(super) error: Option<&'a str>,
    pub(super) failure_reason: Option<&'static str>,
    pub(super) failure_retryable: bool,
    pub(super) turn_exit_reason: &'static str,
    /// The messages after the question. `history_offset` says that no older ones are in the list.
    pub(super) messages: [&'a Message; 1],
    pub(super) history_offset: usize,
    pub(super) session_id: &'a SessionId,
    pub(super) model: Option<&'a str>,
    pub(super) provider: Option<&'a str>,
    pub(super) api_calls: u64,
    /// The tokens of the chat from its start to the end of this turn.
    #[serde(flatten)]
    pub(super) tokens: Usage,
    pub(super) estimated_cost_usd: f64,
    pub(super) cost_status: &'static str,
    pub(super) cost_source: &'static str,
}
