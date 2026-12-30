//! What a surface learns while tools run.
//!
//! The names and fields are those of `tui_gateway/contracts/events.py` in Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_types::JsonObject;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{
    json_fmt::json_loads,
    traits::{BoxFuture, ToolOutput},
};

/// Tool lifecycle events emitted to UI/gateway surfaces.
///
/// Serialized, each event is the payload of the contract with the name of the event in `event`. The executor fills what
/// a tool call has; a surface adds the parts that only it knows, in [`StartedView`] and [`CompletedView`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "event")]
pub enum ToolLifecycleEvent {
    /// The model is writing a tool call's arguments.
    #[serde(rename = "tool.generating")]
    Generating { name: String },
    /// A tool call began.
    #[serde(rename = "tool.start")]
    Started {
        tool_id: String,
        name: String,
        /// Absent if the call has no arguments.
        #[serde(skip_serializing_if = "is_empty_object")]
        args: Value,
        /// For the process only: [`ToolContext::exact_args`](crate::ToolContext::exact_args) of the call.
        #[serde(skip)]
        exact_args: Option<Arc<JsonObject>>,
        #[serde(flatten)]
        view: Box<StartedView>,
    },
    /// Live progress of a running tool.
    #[serde(rename = "tool.progress")]
    Progress {
        tool_id: String,
        name: String,
        progress: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        percent: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// A tool call finished. A refused call gets no such event.
    #[serde(rename = "tool.complete")]
    Completed {
        tool_id: String,
        name: String,
        args: Value,
        duration_s: f64,
        /// On the wire, a text with JSON becomes its value.
        #[serde(serialize_with = "parsed_result")]
        result: ToolOutput,
        /// For the process only; the contract has no such field.
        #[serde(skip)]
        is_error: bool,
        #[serde(flatten)]
        view: Box<CompletedView>,
    },
    /// The output of an untrusted source looks like an attack on the model.
    #[serde(rename = "tool.output_risk")]
    OutputRisk {
        tool_id: String,
        name: String,
        #[serde(flatten)]
        risk: OutputRisk,
    },
}

/// The optional parts of `tool.start`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct StartedView {
    /// A short text for the row, for example the start of the command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<ToolLabel>>,
}

/// The optional parts of `tool.complete`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CompletedView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_diff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todos: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<ToolLabel>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
}

/// What one inner call of the `tool_call` bridge is, in words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolLabel {
    pub kind: ToolLabelKind,
    pub app: String,
    pub action: String,
    pub emoji: String,
    pub text: String,
    pub name: String,
    #[serde(default)]
    pub preview: String,
}

/// Which surface an inner call runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolLabelKind {
    Connector,
    Mcp,
    Tool,
}

/// `_tool_output_risk`: what the scan of an untrusted output found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRisk {
    pub risk: RiskLevel,
    pub findings: Vec<String>,
    pub redacted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    High,
}

fn is_empty_object(args: &Value) -> bool {
    args.as_object().is_none_or(serde_json::Map::is_empty)
}

fn parsed_result<S: Serializer>(result: &ToolOutput, serializer: S) -> Result<S::Ok, S::Error> {
    let parsed = result.as_text().and_then(|text| json_loads(text).ok());
    parsed
        .unwrap_or_else(|| result.to_wire_value())
        .serialize(serializer)
}

/// Sink that receives [`ToolLifecycleEvent`] notifications during tool execution.
pub trait ToolEventSink: Send + Sync {
    /// Emits one event. A tool starts only after its event: a surface can read the file of an edit before it changes.
    fn emit(&self, event: ToolLifecycleEvent) -> BoxFuture<'_, ()>;

    /// A line for the person that belongs to no call (`_vprint` with `force`).
    fn print(&self, _line: String) {}
}

/// Event sink that discards all events.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopEventSink;

impl ToolEventSink for NoopEventSink {
    fn emit(&self, _event: ToolLifecycleEvent) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// Event sink that records all emitted events in memory (useful for tests and inspection).
#[derive(Debug, Default)]
pub struct RecordingEventSink {
    events: Mutex<Vec<ToolLifecycleEvent>>,
}

impl RecordingEventSink {
    /// Creates an empty recording sink.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a snapshot of all recorded events in emission order.
    #[must_use]
    pub fn events(&self) -> Vec<ToolLifecycleEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Clears recorded events.
    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl ToolEventSink for RecordingEventSink {
    fn emit(&self, event: ToolLifecycleEvent) -> BoxFuture<'_, ()> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
        Box::pin(async {})
    }
}

/// Event sink backed by a Tokio unbounded channel for gateway / UI streaming.
#[derive(Clone, Debug)]
pub struct ChannelEventSink {
    tx: mpsc::UnboundedSender<ToolLifecycleEvent>,
}

impl ChannelEventSink {
    /// Wraps an unbounded sender.
    #[must_use]
    pub const fn new(tx: mpsc::UnboundedSender<ToolLifecycleEvent>) -> Self {
        Self { tx }
    }
}

impl ToolEventSink for ChannelEventSink {
    fn emit(&self, event: ToolLifecycleEvent) -> BoxFuture<'_, ()> {
        if self.tx.send(event).is_err() {
            tracing::debug!("tool event dropped: its receiver is gone");
        }
        Box::pin(async {})
    }
}
