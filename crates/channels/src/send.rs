use std::time::Duration;

use crate::text::{first_characters, last_characters};

const APPROVAL_PROMPT: &str = "is_approval_prompt";

/// Where a message goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recipient {
    pub chat_id: String,
    /// The part of the chat, for chat apps that have one.
    pub thread_id: Option<String>,
    /// The id of the message that this one answers.
    pub reply_to: Option<String>,
    /// Whether this is a final response to notify the recipient about.
    pub notify: Option<bool>,
    /// Telegram-specific reply, direct-message and forum topic routing.
    pub telegram: Option<crate::TelegramRoute>,
    /// What a relay hands on to the connector with the message. Others read only the mark of
    /// [`Self::as_approval_prompt`].
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

impl Recipient {
    #[must_use]
    pub fn chat(chat_id: impl Into<String>) -> Self {
        Self {
            chat_id: chat_id.into(),
            ..Self::default()
        }
    }

    /// Marks a message in the middle of a turn. In a chat where the growing answer is the message, the first one without
    /// this mark is its end.
    #[must_use]
    pub fn interim(mut self) -> Self {
        self.metadata
            .insert("_interim_send".to_owned(), true.into());
        self
    }

    /// Marks a question about a command. A chat app that makes no sound in the middle of a turn makes one for it, because
    /// the command waits.
    #[must_use]
    pub fn as_approval_prompt(mut self) -> Self {
        self.metadata
            .insert(APPROVAL_PROMPT.to_owned(), true.into());
        self
    }

    pub(crate) fn is_approval_prompt(&self) -> bool {
        self.metadata.get(APPROVAL_PROMPT) == Some(&true.into())
    }
}

/// What came out of sending.
pub type SendResult = Result<Sent, SendError>;

pub(crate) fn link(mut result: SendResult) -> SendResult {
    match &mut result {
        Ok(sent) => sent.link_fallback = true,
        Err(error) => error.link_fallback = true,
    }
    result
}

/// The chat app took the message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// The main id returned by the platform. A split send can return more ids below.
    pub message_id: Option<String>,
    /// Additional message ids in send order for a split payload.
    pub continuation_message_ids: Vec<String>,
    /// The recipient got a link in place of an upload.
    pub link_fallback: bool,
    /// Additional adapter-specific response data, when available.
    pub raw_response: Option<Box<serde_json::Value>>,
    /// A skipped draft may be tried again after this delay.
    pub retry_after: Option<Duration>,
}

impl Sent {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            message_id: Some(id.into()),
            ..Self::default()
        }
    }
}

/// The chat app did not take the message.
#[derive(Clone, Debug, Default, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct SendError {
    /// The reason. It goes to the log, and [`kind`](Self::kind) reads it.
    pub text: String,
    /// If a second try can help.
    pub is_retryable: bool,
    /// If neither a second try nor a plain text can help, for example because the login is wrong.
    pub is_final: bool,
    /// How long the chat app wants to have no message.
    pub retry_after: Option<Duration>,
    /// The parts of a long message that arrived before the error. Nobody must send them again.
    pub delivered: Option<Delivered>,
    /// IDs returned on a partially successful send or edit.
    pub ids: Option<Box<DeliveryIds>>,
    /// A media failure already displayed a link or notice to the recipient.
    pub link_fallback: bool,
    /// Additional adapter-specific response data, when available.
    pub raw_response: Option<Box<serde_json::Value>>,
}

/// Message IDs returned together with a partial failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeliveryIds {
    pub message_id: Option<String>,
    pub continuation_message_ids: Vec<String>,
}

/// How much of a long message arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delivered {
    pub parts: usize,
    pub of: usize,
}

impl SendError {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// The error for a thing that the chat app does not have.
    #[must_use]
    pub fn not_supported() -> Self {
        Self::new("Not supported")
    }

    /// Adds that some parts of the message arrived before the error.
    #[must_use]
    pub fn after_parts(mut self, parts: usize, of: usize) -> Self {
        self.delivered = (parts > 0).then_some(Delivered { parts, of });
        self
    }

    #[must_use]
    pub fn kind(&self) -> SendErrorKind {
        SendErrorKind::of(&self.text)
    }

    /// If the connector of a relay does not let this agent write to the chat. Then no other message may go there.
    #[must_use]
    pub fn is_declined(&self) -> bool {
        match self.raw_response.as_deref() {
            Some(raw) if raw.is_object() => crate::relay::declined(raw),
            _ => {
                let text = self.text.to_lowercase();
                !text.contains("ack lost") && text.contains("egress declined:")
            }
        }
    }

    /// If the connection failed. Then the message did not arrive, and a second try is safe.
    pub(crate) fn is_network_fault(&self) -> bool {
        has_any(&self.text.to_lowercase(), &NETWORK_FAULTS)
    }

    /// If no answer came in time. Then the message can have arrived.
    pub(crate) fn is_timeout(&self) -> bool {
        const TIMEOUTS: [&str; 3] = ["timed out", "readtimeout", "writetimeout"];
        has_any(&self.text.to_lowercase(), &TIMEOUTS)
    }
}

/// The kinds of errors, the same for each chat app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendErrorKind {
    TooLong,
    /// The chat app does not take the formatting.
    BadFormat,
    /// The bot must not write to this chat.
    Forbidden,
    /// The chat, or a message in it, does not exist.
    NotFound,
    RateLimited,
    /// The connection failed.
    Transient,
    Unknown,
}

const NETWORK_FAULTS: [&str; 9] = [
    "connecterror",
    "connectionerror",
    "connectionreset",
    "connectionrefused",
    "connecttimeout",
    "network",
    "broken pipe",
    "remotedisconnected",
    "eoferror",
];

impl SendErrorKind {
    /// Finds the kind from the text of the chat app. The first kind that fits is the right one.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let text = text.to_lowercase();
        let has = |parts: &[&str]| has_any(&text, parts);
        if has(&["message_too_long", "too long"]) {
            Self::TooLong
        } else if has(&[
            "can't parse entities",
            "cant parse entities",
            "can't find end",
            "unsupported start tag",
        ]) || (text.contains("entity") && text.contains("parse"))
            || (text.contains("bad request") && text.contains("entit"))
        {
            Self::BadFormat
        } else if has(&[
            "forbidden",
            "bot was blocked",
            "blocked by the user",
            "user is deactivated",
            "not enough rights",
            "have no rights",
            "not a member",
        ]) {
            Self::Forbidden
        } else if has(&[
            "chat not found",
            "message to edit not found",
            "message to reply not found",
            "thread not found",
            "topic_deleted",
            "message_id_invalid",
        ]) {
            Self::NotFound
        } else if has(&["flood", "too many requests", "retry after", "rate limit"]) {
            Self::RateLimited
        } else if has(&NETWORK_FAULTS) {
            Self::Transient
        } else {
            Self::Unknown
        }
    }
}

fn has_any(text: &str, parts: &[&str]) -> bool {
    parts.iter().any(|part| text.contains(part))
}

/// Hides the middle of a phone number for the log.
pub(crate) fn hide_phone(number: &str) -> String {
    let start = |count| first_characters(number, count);
    let end = |count| last_characters(number, count);
    match number.chars().count() {
        0 => "<none>".to_owned(),
        1..=4 => "****".to_owned(),
        5..=8 => format!("{}****{}", start(2), end(2)),
        _ => format!("{}****{}", start(4), end(4)),
    }
}
