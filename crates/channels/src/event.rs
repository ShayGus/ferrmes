use std::path::PathBuf;

use indexmap::IndexMap;

/// A message that came in, in the same form for each chat app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageEvent {
    pub text: String,
    pub kind: MessageKind,
    pub source: SessionSource,
    /// The id that the chat app gave to the message. It is empty if the chat app gave none.
    pub message_id: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<RepliedMessage>,
    /// What the chat app sent.
    pub raw: RawMessage,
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
}

/// The chat apps, and the other ways to the gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    A2a,
    ApiServer,
    Email,
    Relay,
    Sms,
    Telegram,
    Webhook,
    WhatsApp,
    WhatsAppBusiness,
}

impl Platform {
    /// The name that Hermes gives to the chat app, for example in `config.yaml`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A2a => "a2a",
            Self::ApiServer => "api_server",
            Self::Email => "email",
            Self::Relay => "relay",
            Self::Sms => "sms",
            Self::Telegram => "telegram",
            Self::Webhook => "webhook",
            Self::WhatsApp => "whatsapp",
            Self::WhatsAppBusiness => "whatsapp_cloud",
        }
    }

    /// The name in the log lines that Hermes writes for each channel.
    pub(crate) fn log_name(self) -> &'static str {
        match self {
            Self::A2a => "A2A",
            Self::ApiServer => "Api_Server",
            Self::Email => "Email",
            Self::Relay => "Relay",
            Self::Sms => "Sms",
            Self::Telegram => "Telegram",
            Self::Webhook => "Webhook",
            Self::WhatsApp => "Whatsapp",
            Self::WhatsAppBusiness => "Whatsapp_Cloud",
        }
    }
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
    /// The message that starts the turn.
    pub message_id: Option<String>,
}

impl SessionSource {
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
            message_id: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKind {
    /// A chat with one person.
    Direct,
    Group,
    Channel,
    Thread,
}

impl ChatKind {
    /// The name that Hermes gives to the kind.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "dm",
            Self::Group => "group",
            Self::Channel => "channel",
            Self::Thread => "thread",
        }
    }
}
