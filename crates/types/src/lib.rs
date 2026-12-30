//! The chats and messages of ferrmes.
//!
//! These types know nothing about a database or a network. A message has one type for each role, so a tool result
//! cannot end up in the message of a user:
//!
//! ```
//! use ferrmes_types::{AssistantMessage, Message, NewMessage, ToolCall, ToolMessage};
//! use serde_json::json;
//!
//! let call = ToolCall::from(json!({"id": "call_1", "function": {"name": "terminal", "arguments": "{}"}}));
//! let request = AssistantMessage { tool_calls: vec![call], ..AssistantMessage::default() };
//! let result = ToolMessage { call_id: Some("call_1".into()), ..ToolMessage::new("3 files") };
//! let turn: [NewMessage; 2] = [request.into(), result.into()];
//! assert!(matches!(turn[1].body, Message::Tool(_)));
//! ```

mod ids;
mod json;
mod message;
pub mod python_text;
mod repr;
mod session;
mod timestamp;
mod unusual;

pub use ids::{
    EmptyIdError, MessageId, MessageUid, PlatformMessageId, SessionId, Source, StoredMessageId,
    ToolCallId, ToolCallUid,
};
pub use json::{Json, JsonError, JsonObject, decode_json_text, python_float};
pub use message::{
    AssistantMessage, BatchMessage, BatchReplay, CallUids, Content, Effect, Message,
    MessageDetails, MessageLinks, NewMessage, OtherMessage, ProviderJson, Reasoning, Role,
    StoredMessage, SystemMessage, ToolCall, ToolCallUids, ToolMessage, UserMessage,
};
pub use repr::{bytes_repr, float_repr, str_repr};
/// Text that can have half of a surrogate pair, as a text of Python can.
pub use rustpython_wtf8::{CodePoint, Wtf8, Wtf8Buf};
pub use session::{
    ModelConfig, NewSession, Route, Session, SessionDetails, SessionLineageKind, SessionParent,
    SessionUsage,
};
pub use timestamp::Timestamp;
pub use unusual::{StoredValue, UnusualValues};
