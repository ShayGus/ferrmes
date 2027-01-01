use std::path::PathBuf;

use indexmap::IndexMap;

/// A message that came in, in the same form for each chat app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageEvent {
    pub timestamp: std::time::SystemTime,
    pub received_at: std::time::SystemTime,
    pub reply_anchor_override: Option<String>,
    pub text: String,
    pub kind: MessageKind,
    pub source: SessionSource,
    /// The actual sender can differ from the identity of a shared chat.
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    /// The id that the chat app gave to the message. It is empty if the chat app gave none.
    pub message_id: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<RepliedMessage>,
    /// What the chat app sent.
    pub raw: RawMessage,
    /// For each attachment, whether its text is already in the message. Missing means unknown.
    pub media_text_inlined: Vec<Option<bool>>,
    /// The sender explicitly addressed the bot, or explicitly did not.
    pub reply_expected: Option<bool>,
    /// A webhook producer cannot issue commands to the gateway.
    pub allow_gateway_control: bool,
    /// The platform's update identifier, independent of the message id.
    pub platform_update_id: Option<i64>,
    pub edit_revision: Option<String>,
    pub channel_prompt: Option<String>,
    pub channel_context: Option<String>,
    pub auto_skill: Option<AutoSkill>,
    pub telegram_observed_media: Option<ObservedMedia>,
    pub telegram_typed_text: Option<String>,
    pub telegram_replied_voice: bool,
    pub whatsapp: Option<WhatsAppMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservedMedia {
    pub kind: crate::FileKind,
    pub name: String,
    pub length: usize,
}

impl MessageEvent {
    pub(crate) fn absorb_reply_expected(&mut self, other: Option<bool>) {
        if self.reply_expected != Some(true) && other != Some(false) {
            self.reply_expected = other;
        }
    }

    #[must_use]
    pub fn new(
        source: SessionSource,
        text: impl Into<String>,
        kind: MessageKind,
        raw: RawMessage,
    ) -> Self {
        let received_at = std::time::SystemTime::now();
        Self {
            timestamp: received_at,
            received_at,
            reply_anchor_override: None,
            text: text.into(),
            kind,
            message_id: source.message_id.clone().unwrap_or_default(),
            user_id: None,
            user_name: None,
            source,
            raw,
            attachments: Vec::new(),
            reply_to: None,
            media_text_inlined: Vec::new(),
            reply_expected: None,
            allow_gateway_control: true,
            platform_update_id: None,
            edit_revision: None,
            channel_prompt: None,
            channel_context: None,
            auto_skill: None,
            telegram_observed_media: None,
            telegram_typed_text: None,
            telegram_replied_voice: false,
            whatsapp: None,
        }
    }
}

/// An automatically selected skill or ordered list of skills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoSkill {
    One(String),
    Many(Vec<String>),
}

/// Fields supplied by the local `WhatsApp` bridge in addition to the message text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WhatsAppMessage {
    pub native_type: Option<String>,
    pub native: Option<serde_json::Value>,
    pub from_owner: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Text,
    Location,
    Photo,
    Video,
    Audio,
    Voice,
    Document,
    Sticker,
    Command,
}

impl MessageKind {
    /// The name that Hermes gives to the kind.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Location => "location",
            Self::Photo => "photo",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Voice => "voice",
            Self::Document => "document",
            Self::Sticker => "sticker",
            Self::Command => "command",
        }
    }
}

/// A file that came with a message. It is in the file cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub path: PathBuf,
    pub media_type: String,
    pub original_name: Option<String>,
}

impl Attachment {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, media_type: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            media_type: media_type.into(),
            original_name: None,
        }
    }
}

/// The older message that a message answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepliedMessage {
    pub message_id: Option<String>,
    pub text: Option<String>,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    /// If ferrmes wrote it.
    pub is_own: bool,
}

/// The message in the form of the chat app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawMessage {
    /// The fields of a web form. A field can have more than one value.
    Form(IndexMap<String, Vec<String>>),
    /// The vendor payload, including fields added after the adapter was released.
    Json(serde_json::Value),
    /// Email does not pass its source message to the gateway.
    None,
}

/// The chat apps, and the other ways to the gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    A2A,
    ApiServer,
    BlueBubbles,
    Buzz,
    Discord,
    Email,
    GoogleChat,
    Irc,
    Line,
    Local,
    Matrix,
    Mattermost,
    MsGraphWebhook,
    Ntfy,
    Photon,
    Raft,
    Relay,
    Signal,
    Simplex,
    Slack,
    Sms,
    Teams,
    Telegram,
    Webhook,
    WhatsApp,
    WhatsAppBusiness,
}

impl Platform {
    /// Resolve the platform name of a relayed message without keeping input
    /// strings alive in the gateway. Unknown names belong to the relay.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match crate::python::strip(name).to_ascii_lowercase().as_str() {
            "a2a" => Some(Self::A2A),
            "api_server" => Some(Self::ApiServer),
            "bluebubbles" => Some(Self::BlueBubbles),
            "buzz" => Some(Self::Buzz),
            "discord" => Some(Self::Discord),
            "email" => Some(Self::Email),
            "google_chat" => Some(Self::GoogleChat),
            "irc" => Some(Self::Irc),
            "line" => Some(Self::Line),
            "local" => Some(Self::Local),
            "matrix" => Some(Self::Matrix),
            "mattermost" => Some(Self::Mattermost),
            "msgraph_webhook" => Some(Self::MsGraphWebhook),
            "ntfy" => Some(Self::Ntfy),
            "photon" => Some(Self::Photon),
            "raft" => Some(Self::Raft),
            "relay" => Some(Self::Relay),
            "signal" => Some(Self::Signal),
            "simplex" => Some(Self::Simplex),
            "slack" => Some(Self::Slack),
            "sms" => Some(Self::Sms),
            "teams" => Some(Self::Teams),
            "telegram" => Some(Self::Telegram),
            "webhook" => Some(Self::Webhook),
            "whatsapp" => Some(Self::WhatsApp),
            "whatsapp_cloud" => Some(Self::WhatsAppBusiness),
            _ => None,
        }
    }

    /// The name that Hermes gives to the chat app, for example in `config.yaml`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A2A => "a2a",
            Self::ApiServer => "api_server",
            Self::BlueBubbles => "bluebubbles",
            Self::Buzz => "buzz",
            Self::Discord => "discord",
            Self::Email => "email",
            Self::GoogleChat => "google_chat",
            Self::Irc => "irc",
            Self::Line => "line",
            Self::Local => "local",
            Self::Matrix => "matrix",
            Self::Mattermost => "mattermost",
            Self::MsGraphWebhook => "msgraph_webhook",
            Self::Ntfy => "ntfy",
            Self::Photon => "photon",
            Self::Raft => "raft",
            Self::Relay => "relay",
            Self::Signal => "signal",
            Self::Simplex => "simplex",
            Self::Slack => "slack",
            Self::Sms => "sms",
            Self::Teams => "teams",
            Self::Telegram => "telegram",
            Self::Webhook => "webhook",
            Self::WhatsApp => "whatsapp",
            Self::WhatsAppBusiness => "whatsapp_cloud",
        }
    }

    /// The name in the log lines that Hermes writes for each channel.
    #[must_use]
    pub fn log_name(self) -> &'static str {
        match self {
            Self::A2A => "A2A",
            Self::ApiServer => "Api_Server",
            Self::BlueBubbles => "Bluebubbles",
            Self::Buzz => "Buzz",
            Self::Discord => "Discord",
            Self::Email => "Email",
            Self::GoogleChat => "Google_Chat",
            Self::Irc => "Irc",
            Self::Line => "Line",
            Self::Local => "Local",
            Self::Matrix => "Matrix",
            Self::Mattermost => "Mattermost",
            Self::MsGraphWebhook => "Msgraph_Webhook",
            Self::Ntfy => "Ntfy",
            Self::Photon => "Photon",
            Self::Raft => "Raft",
            Self::Relay => "Relay",
            Self::Signal => "Signal",
            Self::Simplex => "Simplex",
            Self::Slack => "Slack",
            Self::Sms => "Sms",
            Self::Teams => "Teams",
            Self::Telegram => "Telegram",
            Self::Webhook => "Webhook",
            Self::WhatsApp => "Whatsapp",
            Self::WhatsAppBusiness => "Whatsapp_Cloud",
        }
    }
}

/// The additional routing data of a message received through the relay.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelaySource {
    pub chat_type: Option<String>,
    pub user_id_alt: Option<String>,
    pub chat_id_alt: Option<String>,
    pub scope_id: Option<String>,
    pub parent_chat_id: Option<String>,
    pub profile: Option<String>,
    pub auto_thread_initial_name: Option<String>,
    pub prospective_thread_id: Option<String>,
    pub auto_thread_created: bool,
}

/// Where a message comes from, and where the answer goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSource {
    pub platform: Platform,
    pub chat_id: String,
    pub chat_name: Option<String>,
    pub chat_kind: ChatKind,
    pub chat_topic: Option<String>,
    pub thread_id: Option<String>,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    /// If the sender is a program.
    pub is_bot: bool,
    pub shared_session: bool,
    pub relay: Option<RelaySource>,
    /// The message that starts the turn.
    pub message_id: Option<String>,
}

pub(crate) fn bot_users(value: &serde_json::Value) -> Vec<String> {
    let ids: Vec<String> = match value {
        serde_json::Value::String(csv) => csv.split(',').map(str::to_owned).collect(),
        serde_json::Value::Array(list) => list.iter().map(crate::python::json_str).collect(),
        _ => return Vec::new(),
    };
    ids.iter()
        .map(|s| crate::python::strip(s))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

impl SessionSource {
    pub(crate) fn mark_bot(&mut self, ids: &[String]) {
        self.is_bot |= self
            .user_id
            .as_ref()
            .is_some_and(|id| !id.is_empty() && ids.contains(id));
    }

    /// A chat with one person, about whom nothing else is known.
    #[must_use]
    pub fn new(platform: Platform, chat_id: impl Into<String>) -> Self {
        Self {
            platform,
            chat_id: chat_id.into(),
            chat_name: None,
            chat_kind: ChatKind::Direct,
            chat_topic: None,
            thread_id: None,
            user_id: None,
            user_name: None,
            is_bot: false,
            shared_session: false,
            relay: None,
            message_id: None,
        }
    }

    /// The type of the chat as Hermes saves it. A connector can send one that [`ChatKind`] does not have.
    #[must_use]
    pub fn chat_type(&self) -> &str {
        let relay = self.relay.as_ref();
        relay
            .and_then(|relay| relay.chat_type.as_deref())
            .unwrap_or_else(|| self.chat_kind.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKind {
    Ambiguous,
    /// A chat with one person.
    Direct,
    Group,
    Channel,
    Thread,
    Webhook,
    Forum,
    Api,
}

impl ChatKind {
    /// The kind with this name. A connector may use names of its own.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match crate::python::strip(name).to_lowercase().as_str() {
            "" => Self::Ambiguous,
            "dm" | "private" | "direct" => Self::Direct,
            "channel" => Self::Channel,
            "thread" => Self::Thread,
            "webhook" => Self::Webhook,
            "forum" => Self::Forum,
            "api" => Self::Api,
            _ => Self::Group,
        }
    }

    /// The name that Hermes gives to the kind.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "dm",
            Self::Ambiguous => "",
            Self::Group => "group",
            Self::Channel => "channel",
            Self::Thread => "thread",
            Self::Webhook => "webhook",
            Self::Api => "api",
            Self::Forum => "forum",
        }
    }
}
