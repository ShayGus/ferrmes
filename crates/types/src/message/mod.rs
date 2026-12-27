//! Messages. Each role has its own type, with only the values that belong to the role.

mod assistant;
mod content;
mod role;
mod tool;

use std::collections::BTreeMap;

use crate::{
    JsonObject, MessageUid, PlatformMessageId, StoredMessageId, Timestamp, ToolCallId, ToolCallUid,
    UnusualValues, Wtf8Buf,
};

pub use assistant::{AssistantMessage, ProviderJson, Reasoning, ToolCall};
pub use content::Content;
pub use role::Role;
pub use tool::{Effect, ToolMessage};

/// What somebody says in a chat. The two large kinds are in a box, so that the others take less memory.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    System(SystemMessage),
    User(UserMessage),
    Assistant(Box<AssistantMessage>),
    Tool(ToolMessage),
    Other(Box<OtherMessage>),
}

/// Instructions for the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemMessage {
    pub content: Content,
}

/// What a person or a program asks the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserMessage {
    pub content: Content,
}

/// A message that fits no role type.
///
/// Hermes takes each name as a role, and each value with each role. A file of Hermes can have such a message, and this
/// type keeps all of it. New code should use the types of the roles.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherMessage {
    pub role: Role,
    pub content: Content,
    pub tool_calls: Vec<ToolCall>,
    pub reasoning: Reasoning,
    pub finish_reason: Option<String>,
    pub token_count: Option<i64>,
    pub call_id: Option<ToolCallId>,
    pub tool_name: Option<String>,
    pub effect: Option<Effect>,
}

impl SystemMessage {
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

impl UserMessage {
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

impl OtherMessage {
    #[must_use]
    pub fn new(role: Role, content: impl Into<Content>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            reasoning: Reasoning::default(),
            finish_reason: None,
            token_count: None,
            call_id: None,
            tool_name: None,
            effect: None,
        }
    }

    /// The type of the role, if it has a place for each value of this message.
    #[must_use]
    pub fn into_role_type(self) -> Message {
        let is_answer = !self.tool_calls.is_empty()
            || self.reasoning != Reasoning::default()
            || self.finish_reason.is_some()
            || self.token_count.is_some();
        let is_result = self.call_id.is_some() || self.tool_name.is_some() || self.effect.is_some();
        match (&self.role, is_answer, is_result) {
            (Role::System, false, false) => Message::from(SystemMessage::new(self.content)),
            (Role::User, false, false) => Message::from(UserMessage::new(self.content)),
            (Role::Assistant, _, false) => Message::from(AssistantMessage {
                content: self.content,
                tool_calls: self.tool_calls,
                reasoning: self.reasoning,
                finish_reason: self.finish_reason,
                token_count: self.token_count,
            }),
            (Role::Tool, false, _) => Message::from(ToolMessage {
                content: self.content,
                call_id: self.call_id,
                tool_name: self.tool_name,
                effect: self.effect,
            }),
            _ => Message::from(self),
        }
    }
}

impl From<SystemMessage> for Message {
    fn from(message: SystemMessage) -> Self {
        Self::System(message)
    }
}

impl From<UserMessage> for Message {
    fn from(message: UserMessage) -> Self {
        Self::User(message)
    }
}

impl From<AssistantMessage> for Message {
    fn from(message: AssistantMessage) -> Self {
        Self::Assistant(Box::new(message))
    }
}

impl From<ToolMessage> for Message {
    fn from(message: ToolMessage) -> Self {
        Self::Tool(message)
    }
}

impl From<OtherMessage> for Message {
    fn from(message: OtherMessage) -> Self {
        Self::Other(Box::new(message))
    }
}

/// A message to save.
#[derive(Clone, Debug, PartialEq)]
pub struct NewMessage {
    pub body: Message,
    /// A missing time or one that fails [the trust check](Timestamp::is_trusted) uses the write clock.
    /// After each message in a batch, the clock advances one microsecond past the later of its
    /// current value and the saved timestamp.
    pub timestamp: Option<Timestamp>,
    /// `None` gets a new one.
    pub uid: Option<MessageUid>,
    pub details: MessageDetails,
}

impl<T: Into<Message>> From<T> for NewMessage {
    fn from(message: T) -> Self {
        Self {
            body: message.into(),
            timestamp: None,
            uid: None,
            details: MessageDetails::default(),
        }
    }
}

/// How a caller proves that a submitted message came from a durable row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BatchReplay {
    #[default]
    Fresh,
    Restored {
        tool_write_retry: bool,
    },
    Addressed {
        target: crate::MessageId,
        snapshot: Option<String>,
    },
    Logical {
        snapshot: String,
    },
}

/// A message to save together with others. Only a group stores these additional values.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchMessage {
    pub message: NewMessage,
    /// The links that the caller already knows. The store makes the missing ones.
    pub links: MessageLinks,
    /// What the message says about the use of data. The database has it in the display metadata.
    pub data_use: Vec<Wtf8Buf>,
    pub replay: BatchReplay,
}

impl<T: Into<NewMessage>> From<T> for BatchMessage {
    fn from(message: T) -> Self {
        Self {
            message: message.into(),
            links: MessageLinks::default(),
            data_use: Vec::new(),
            replay: BatchReplay::Fresh,
        }
    }
}

/// A message as the database has it.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredMessage {
    pub id: StoredMessageId,
    pub body: Message,
    /// `None` if the stored value is no number.
    pub timestamp: Option<Timestamp>,
    pub uid: Option<MessageUid>,
    pub details: MessageDetails,
    pub links: MessageLinks,
    /// The field of each of these values is empty.
    pub unusual: UnusualValues,
}

/// What a message of each role can have besides its content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageDetails {
    pub platform_message_id: Option<PlatformMessageId>,
    /// The bot only saw the message in a group. Nobody sent it to the bot.
    pub observed: bool,
    /// The message is the summary of a chat that Hermes made shorter.
    pub compressed_summary: bool,
    /// The text that the model got, if it is not the content.
    pub api_content: Option<String>,
    /// How to show the message to a person, for example `steer` or `hidden`. Plugins add their own kinds.
    pub display_kind: Option<String>,
    pub display_metadata: JsonObject,
}

/// How a message belongs to other messages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageLinks {
    /// The messages that Hermes joined into this one.
    pub absorbed: Vec<MessageUid>,
    /// The fixed ids of the tool calls in this message.
    pub tool_calls: ToolCallUids,
    /// The call that this tool result answers.
    pub answered_call: Option<ToolCallUid>,
}

/// The fixed ids of the tool calls in one message, by the id that the provider gave.
pub type ToolCallUids = BTreeMap<ToolCallId, CallUids>;

/// The fixed ids for one id of a provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallUids {
    /// All calls with the id have this one.
    One(ToolCallUid),
    /// Hermes joined two answers that use the same id. Each call with the id has its own one, in order.
    Each(Vec<ToolCallUid>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_takes_the_type_of_its_role() {
        let message = |role| OtherMessage::new(role, "text").into_role_type();
        assert_eq!(message(Role::System), SystemMessage::new("text").into());
        assert_eq!(message(Role::User), UserMessage::new("text").into());
        assert_eq!(
            message(Role::Assistant),
            AssistantMessage::new("text").into()
        );
        assert_eq!(message(Role::Tool), ToolMessage::new("text").into());
        assert!(matches!(
            message(Role::from("strange")),
            Message::Other(other) if other.role.as_str() == "strange"
        ));
    }

    #[test]
    fn a_value_that_the_role_has_no_place_for_is_kept() {
        let user = OtherMessage {
            tool_calls: vec![true.into()],
            ..OtherMessage::new(Role::User, "text")
        };
        let tool = OtherMessage {
            finish_reason: Some("stop".to_owned()),
            ..OtherMessage::new(Role::Tool, "text")
        };
        let assistant = OtherMessage {
            tool_name: Some("terminal".to_owned()),
            ..OtherMessage::new(Role::Assistant, "text")
        };
        for message in [user, tool, assistant] {
            assert_eq!(message.clone().into_role_type(), Message::from(message));
        }
    }
}
