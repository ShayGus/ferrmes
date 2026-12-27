//! Chats. Hermes calls them sessions.

use serde_json::Value;

use crate::{Json, JsonObject, SessionId, Source, Timestamp, UnusualValues};

/// A chat to save.
#[derive(Clone, Debug, PartialEq)]
pub struct NewSession {
    pub id: SessionId,
    pub source: Source,
    pub details: SessionDetails,
    /// The settings of the model for this chat, as Hermes names them.
    pub model_config: JsonObject,
    pub parent: Option<SessionParent>,
}

/// A stored parent edge and any explicit fork marker it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionParent {
    pub id: SessionId,
    pub kind: SessionLineageKind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionLineageKind {
    #[default]
    None,
    Delegate,
    Branch,
    Reset,
}

impl NewSession {
    #[must_use]
    pub fn new(id: SessionId, source: Source) -> Self {
        Self {
            id,
            source,
            details: SessionDetails::default(),
            model_config: JsonObject::default(),
            parent: None,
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
    /// How many turns the gateway ended in this chat.
    pub revision: i64,
    /// How many turns the gateway started in this chat.
    pub generation: i64,
    pub usage: SessionUsage,
    /// The field of each of these values is empty.
    pub unusual: UnusualValues,
}

/// What all answers of a chat used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionUsage {
    /// The tokens of the questions that did not come from the cache of the model server or go into it.
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
    pub reasoning: i64,
    /// The number of answers.
    pub calls: i64,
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

impl Route {
    /// The route of a chat with a person at this computer. `user` is the name of the person for Hermes, for example
    /// `uid:1000`.
    #[must_use]
    pub fn local(chat: &SessionId, user: &str) -> Self {
        let id = chat.as_str();
        // Hermes writes the names in this order.
        let origin = [
            ("platform", Some("local")),
            ("chat_id", Some(id)),
            ("chat_name", None),
            ("chat_type", Some("dm")),
            ("user_id", Some(user)),
            ("user_name", None),
            ("thread_id", None),
            ("chat_topic", None),
        ];
        let origin = origin.map(|(name, text)| {
            (
                name.into(),
                text.map_or_else(|| Value::Null.into(), Json::from),
            )
        });
        Self {
            session_key: Some(format!("agent:main:local:dm:{chat}")),
            user_id: Some(user.to_owned()),
            chat_id: Some(id.to_owned()),
            chat_type: Some("dm".to_owned()),
            origin: origin.into_iter().collect(),
            ..Self::default()
        }
    }
}

/// The stored settings of the model for one chat.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelConfig {
    /// The settings. A chat without any has an empty object.
    Known(JsonObject),
    /// The stored text is not JSON. A writer must not replace it as if the chat had no settings.
    Damaged,
}
