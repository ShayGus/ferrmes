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
mod message;
mod session;
mod timestamp;

pub use ids::{
    EmptyIdError, MessageId, MessageUid, PlatformMessageId, SessionId, Source, ToolCallId,
    ToolCallUid,
};
pub use message::{
    AssistantMessage, BatchMessage, CallUids, Content, Effect, Message, MessageDetails,
    MessageLinks, NewMessage, OtherMessage, ProviderJson, Reasoning, Role, StoredMessage,
    SystemMessage, ToolCall, ToolCallUids, ToolMessage, UserMessage,
};
pub use session::{ModelConfig, NewSession, Route, Session, SessionDetails};
pub use timestamp::{InvalidTimestampError, Timestamp};
