use super::Content;
use crate::ToolCallId;

/// The result of a tool.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolMessage {
    pub content: Content,
    /// The call that the result answers.
    pub call_id: Option<ToolCallId>,
    pub tool_name: Option<String>,
    /// `None` if the tool ended normally.
    pub effect: Option<Effect>,
}

impl ToolMessage {
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
            ..Self::default()
        }
    }
}

/// What a tool did before it stopped too early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The tool did not start, so it changed nothing.
    Nothing,
    /// The tool had started, so it can have changed something.
    Unknown,
    /// A name that Hermes accepts but gives no rules for. Only [`Effect::from`] makes it.
    #[non_exhaustive]
    Other(String),
}

impl Effect {
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Nothing => "none",
            Self::Unknown => "unknown",
            Self::Other(name) => name,
        }
    }
}

impl<T: Into<String>> From<T> for Effect {
    fn from(name: T) -> Self {
        let name = name.into();
        match name.as_str() {
            "none" => Self::Nothing,
            "unknown" => Self::Unknown,
            _ => Self::Other(name),
        }
    }
}
