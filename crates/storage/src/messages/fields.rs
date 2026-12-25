use ferrmes_types::{Content, Effect, Message, Reasoning, Role, ToolCall, ToolCallId};

/// One view of all message types, because the table has the same columns for each role.
#[derive(Clone, Copy)]
pub(super) struct Fields<'a> {
    pub(super) role: &'a Role,
    pub(super) content: &'a Content,
    pub(super) tool_calls: &'a [ToolCall],
    pub(super) reasoning: Option<&'a Reasoning>,
    pub(super) finish_reason: Option<&'a str>,
    pub(super) token_count: Option<i64>,
    pub(super) call_id: Option<&'a ToolCallId>,
    pub(super) tool_name: Option<&'a str>,
    pub(super) effect: Option<&'a Effect>,
}

impl<'a> Fields<'a> {
    pub(super) fn new(role: &'a Role, content: &'a Content) -> Self {
        Self {
            role,
            content,
            tool_calls: &[],
            reasoning: None,
            finish_reason: None,
            token_count: None,
            call_id: None,
            tool_name: None,
            effect: None,
        }
    }

    /// In a group, Hermes keeps the thinking only of the assistant. A single message keeps it for each role.
    pub(super) fn in_batch(self) -> Self {
        let reasoning = self.reasoning.filter(|_| *self.role == Role::Assistant);
        Self { reasoning, ..self }
    }
}

impl<'a> From<&'a Message> for Fields<'a> {
    fn from(message: &'a Message) -> Self {
        match message {
            Message::System(message) => Self::new(&Role::System, &message.content),
            Message::User(message) => Self::new(&Role::User, &message.content),
            Message::Assistant(message) => Self {
                tool_calls: &message.tool_calls,
                reasoning: Some(&message.reasoning),
                finish_reason: message.finish_reason.as_deref(),
                token_count: message.token_count,
                ..Self::new(&Role::Assistant, &message.content)
            },
            Message::Tool(message) => Self {
                call_id: message.call_id.as_ref(),
                tool_name: message.tool_name.as_deref(),
                effect: message.effect.as_ref(),
                ..Self::new(&Role::Tool, &message.content)
            },
            Message::Other(message) => Self {
                role: &message.role,
                content: &message.content,
                tool_calls: &message.tool_calls,
                reasoning: Some(&message.reasoning),
                finish_reason: message.finish_reason.as_deref(),
                token_count: message.token_count,
                call_id: message.call_id.as_ref(),
                tool_name: message.tool_name.as_deref(),
                effect: message.effect.as_ref(),
            },
        }
    }
}
