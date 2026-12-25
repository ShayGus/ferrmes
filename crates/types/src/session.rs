//! Chats. Hermes calls them sessions.

use crate::{JsonObject, SessionId, Source, Timestamp, UnusualValues};

/// A chat to save.
#[derive(Clone, Debug, PartialEq)]
pub struct NewSession {
    pub id: SessionId,
    pub source: Source,
    pub details: SessionDetails,
    /// The settings of the model for this chat, as Hermes names them.
    pub model_config: JsonObject,
}

impl NewSession {
    #[must_use]
    pub fn new(id: SessionId, source: Source) -> Self {
        Self {
            id,
            source,
            details: SessionDetails::default(),
            model_config: JsonObject::default(),
        }
    }
}

/// A chat as the database has it.
///
/// The database has more about a chat, for example its title and its costs. Those values come here together with the
/// parts of the port that write them.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: SessionId,
    /// `None` if the stored text is empty.
    pub source: Option<Source>,
    /// The source of the program that made the chat. A route can change [`source`](Self::source), but not this one.
    pub created_source: Option<Source>,
    pub details: SessionDetails,
    pub model_config: ModelConfig,
    /// The start of 1970 if the stored time is damaged, as in Hermes.
    pub started_at: Timestamp,
    /// `None` if the chat goes on, or if the stored time is damaged.
    pub ended_at: Option<Timestamp>,
    pub end_reason: Option<String>,
    pub message_count: Option<i64>,
    pub tool_call_count: Option<i64>,
    /// The field of each of these values is empty.
    pub unusual: UnusualValues,
}

/// What the program that makes a chat knows about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionDetails {
    pub route: Route,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    /// The folder that the chat works in.
    pub cwd: Option<String>,
    /// The top folder of the Git repository around `cwd`.
    pub git_repo_root: Option<String>,
    /// The profile that the chat belongs to.
    pub profile_name: Option<String>,
}

/// How the messages of a chat come in. The chat app gives the ids and names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// The name that Hermes gives to the whole route.
    pub session_key: Option<String>,
    pub user_id: Option<String>,
    pub chat_id: Option<String>,
    pub chat_type: Option<String>,
    pub thread_id: Option<String>,
    pub display_name: Option<String>,
    /// All that the chat app says about the chat.
    pub origin: JsonObject,
    /// The profile that receives the messages. It can differ from the profile of the chat.
    pub transport_profile: Option<String>,
}

/// The stored settings of the model for one chat.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelConfig {
    /// The settings. A chat without any has an empty object.
    Known(JsonObject),
    /// The stored text is not JSON. A writer must not replace it as if the chat had no settings.
    Damaged,
}
