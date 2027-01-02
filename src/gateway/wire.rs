//! The JSON that the gateway sends about chats, in the form `hermes-gateway-v1`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json, value::RawValue};

use super::{
    ids::{
        AdmissionId, Epoch, Generation, InstanceId, ProfileId, Revision, Sequence, SessionId,
        SubmissionId, SubscriptionId,
    },
    rate_limits::RateLimits,
    saved::ShownRow,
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
    Terminal,
    /// The gateway ended in the middle of the turn.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outcome {
    Completed,
    Failed,
    Interrupted,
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
    /// The place of the message in the chat.
    pub(super) sequence: i64,
    pub(super) status: Status,
    pub(super) outcome: Option<Outcome>,
    pub(super) authority_epoch: Epoch,
    pub(super) execution_generation: Option<Generation>,
}

#[derive(Serialize)]
pub(super) struct ReceiptWithResult<'a> {
    #[serde(flatten)]
    pub(super) receipt: Receipt<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) result: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) usage: Option<Box<RawValue>>,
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
    pub(super) messages: Vec<ShownRow>,
    pub(super) message_count: usize,
    pub(super) running: bool,
    pub(super) authority_epoch: Epoch,
    pub(super) replay_epoch: &'a str,
    pub(super) last_sequence: Sequence,
    pub(super) revision: Revision,
    pub(super) execution_generation: Generation,
    pub(super) pending: Vec<PendingMessage<'a>>,
    /// The open questions to the person.
    pub(super) prompts: Vec<Value>,
    /// Still-waiting server->client requests (such as `sudo` password prompts) for a joining viewer.
    pub(super) open_requests: Vec<Value>,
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
    pub(super) usage: StatusBar<'a>,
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

/// The last event of a subscription that ended because the client read too slowly.
pub(super) fn replay_gap(
    session_id: &SessionId,
    replay_epoch: &str,
    latest_seq: Sequence,
) -> Value {
    json!({"jsonrpc": "2.0", "method": "event", "params": {
        "type": "session.replay_gap",
        "session_id": session_id,
        "payload": {"replay_epoch": replay_epoch, "latest_seq": latest_seq},
    }})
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
    /// The number of [`WholeText`] events before this text.
    pub(super) segment: u32,
    /// The length of the text of this segment before this part, in UTF-16 units.
    pub(super) offset: usize,
}

/// The payload of `message.delta` that closes a text before tools run.
#[derive(Serialize)]
pub(super) struct TextEnd {
    pub(super) text: (),
}

/// The payload of `message.interim`: the whole text beside the calls of an answer.
#[derive(Serialize)]
pub(super) struct WholeText<'a> {
    pub(super) text: &'a str,
    /// Whether the client got all of it in parts.
    pub(super) already_streamed: bool,
    pub(super) turn_id: &'a str,
    pub(super) segment: u32,
}

/// The payload of `agent.step`.
#[derive(Serialize)]
pub(super) struct StepStart {
    /// The number of the request in the turn. The first one has 1.
    pub(super) iteration: u64,
}

/// The payload of `tool.generating`: the model writes a call.
#[derive(Serialize)]
pub(super) struct CallBegins<'a> {
    pub(super) name: &'a str,
}

/// The payload of `agent.print`.
#[derive(Serialize)]
pub(super) struct Printed<'a> {
    pub(super) text: &'a str,
}

/// The payload of `tool.start`, and the first part of [`ToolEnd`].
#[derive(Serialize)]
pub(super) struct ToolStart<'a> {
    pub(super) tool_id: &'a str,
    pub(super) name: &'a str,
    /// The call in a few words.
    pub(super) context: &'a str,
    pub(super) tool_call_id: &'a str,
    pub(super) tool_name: &'a str,
    pub(super) args: &'a Map<String, Value>,
}

/// The payload of `tool.complete`.
#[derive(Serialize)]
pub(super) struct ToolEnd<'a> {
    #[serde(flatten)]
    pub(super) call: ToolStart<'a>,
    pub(super) is_error: bool,
    pub(super) result: &'a str,
    pub(super) duration_s: f64,
    pub(super) inline_diff: Option<&'a str>,
    /// No tool of ferrmes makes a picture.
    pub(super) image_path: Option<&'a str>,
}

/// The payload of `status.update`.
#[derive(Serialize)]
pub(super) struct Line<'a> {
    pub(super) kind: &'static str,
    pub(super) text: &'a str,
}

/// The payload of `thinking.delta`: the text of the line that says what the gateway does now.
#[derive(Serialize)]
pub(super) struct Now<'a> {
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
    /// What a client needs to show the error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) error_surface: Option<Value>,
    /// Tells the person that the answer is not in the database.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) warning: Option<String>,
    /// Why it is not there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) unsaved: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) persisted_turn: Option<SavedTurnEvent<'a>>,
    /// The last thoughts of the model in the turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reasoning: Option<&'a str>,
    /// A turn that did not begin has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) usage: Option<StatusBar<'a>>,
}

/// The rows of a turn in the database.
#[derive(Clone, Debug, Serialize)]
pub(super) struct SavedTurn {
    pub(super) row_ids: Vec<i64>,
    /// Whether the turn is one question and its whole answer.
    pub(super) complete: bool,
    pub(super) user_row_id: i64,
    /// Missing if the file did not take all messages of the turn that have the role of the person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) user_row_ids: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) final_assistant_row_id: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct SavedTurnEvent<'a> {
    #[serde(flatten)]
    pub(super) turn: &'a SavedTurn,
    pub(super) submission_id: &'a SubmissionId,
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
            input_tokens: usage
                .prompt_tokens
                .saturating_sub(usage.cache_read_tokens)
                .saturating_sub(usage.cache_write_tokens),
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
    pub(super) rate_limit: Option<&'a RateLimits>,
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
    pub(super) input: i64,
    pub(super) output: i64,
    pub(super) reasoning: i64,
    pub(super) prompt: i64,
    pub(super) completion: i64,
    pub(super) total: i64,
    pub(super) calls: i64,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) active_subagents: Option<u32>,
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
    /// When the limit of the model server ends, in seconds from 1970.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) failure_resets_at: Option<f64>,
    pub(super) turn_exit_reason: Option<&'a str>,
    #[serde(rename = "_turn_user_row", skip_serializing_if = "Option::is_none")]
    pub(super) question: Option<&'a Value>,
    /// The messages after the question.
    pub(super) messages: &'a [Value],
    #[serde(rename = "_messages_are_turn_suffix")]
    pub(super) has_only_the_turn: bool,
    /// The number of messages that the model had before the question.
    pub(super) history_offset: usize,
    pub(super) persisted_turn: Option<&'a SavedTurn>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) storage_warning: Option<&'a str>,
    pub(super) session_id: &'a str,
    pub(super) model: Option<&'a str>,
    pub(super) api_calls: u64,
    /// The tokens of the chat from its start to the end of this turn.
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    #[serde(flatten)]
    pub(super) of_whole_turn: Option<OfWholeTurn<'a>>,
    /// What the person said to the turn of a program too late.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pending_steer: Option<&'a str>,
}

/// What Hermes knows only about a turn that went to its own end. Such a turn has a `turn_exit_reason`.
#[derive(Serialize)]
pub(super) struct OfWholeTurn<'a> {
    pub(super) provider: Option<&'a str>,
    pub(super) cache_read_tokens: u64,
    pub(super) cache_write_tokens: u64,
    pub(super) reasoning_tokens: u64,
    pub(super) total_tokens: u64,
    pub(super) estimated_cost_usd: f64,
    pub(super) cost_status: &'static str,
    pub(super) cost_source: &'static str,
}
