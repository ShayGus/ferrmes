use super::Content;
use crate::Json;

/// An answer of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssistantMessage {
    pub content: Content,
    /// The tools that the model wants to use.
    pub tool_calls: Vec<ToolCall>,
    pub reasoning: Reasoning,
    /// Why the model stopped, in the words of the provider.
    pub finish_reason: Option<String>,
    pub token_count: Option<i64>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall(Json);

impl ToolCall {
    #[must_use]
    pub fn as_json(&self) -> &Json {
        &self.0
    }
}

impl<T: Into<Json>> From<T> for ToolCall {
    fn from(call: T) -> Self {
        Self(call.into())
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
///
/// Hermes stores a value as `json.dumps` writes it, and a text as it is. A read gives a [`Value`](Self::Value) only if
/// Hermes would write the same text for it. So a message that is read and saved again keeps each character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderJson {
    Value(Json),
    Text(String),
}
