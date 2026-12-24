use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Content;

/// An answer of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssistantMessage {
    pub content: Content,
    /// The tools that the model wants to use.
    pub tool_calls: Vec<ToolCall>,
    pub reasoning: Reasoning,
    /// Why the model stopped, in the words of the provider.
    pub finish_reason: Option<String>,
    pub token_count: Option<u64>,
}

impl AssistantMessage {
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
            ..Self::default()
        }
    }
}

/// A request of the model to use a tool.
///
/// It keeps the JSON of the provider as it came: the next request sends the same call back, and Hermes stores it with
/// the same names in the same order. Hermes accepts each JSON value here, so a reader must not count on an object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall(Value);

impl ToolCall {
    #[must_use]
    pub fn as_json(&self) -> &Value {
        &self.0
    }
}

impl From<Value> for ToolCall {
    fn from(call: Value) -> Self {
        Self(call)
    }
}

/// The thinking of the model. Each provider fills other fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reasoning {
    pub text: Option<String>,
    /// The text that some providers want back with the next request.
    pub content: Option<String>,
    pub details: Option<ProviderJson>,
    /// The two item lists of the Responses API.
    pub codex_reasoning_items: Option<ProviderJson>,
    pub codex_message_items: Option<ProviderJson>,
}

/// JSON that only its provider understands, for example encrypted thinking.
#[derive(Clone, Debug, PartialEq)]
pub enum ProviderJson {
    /// From an answer of the provider.
    Value(Value),
    /// From the database, or from a caller that has it as text. The text can be large, so nobody parses it before it is
    /// needed. It can be damaged.
    Text(String),
}
