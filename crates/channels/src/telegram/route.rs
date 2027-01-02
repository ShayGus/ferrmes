//! Reply ids and topics are independent. A private topic may require a
//! reply anchor even on later chunks of a long reply.

use serde_json::json;

use crate::{Recipient, SendError, python::strip};

use super::{
    api::{Form, is_private},
    settings::{Output, ReplyMode},
};

/// Telegram-specific gateway metadata for a recipient.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TelegramRoute {
    /// Profile whose binding a confirmed topic deletion invalidates.
    pub hermes_profile: Option<String>,
    /// Explicit Bot API channel direct-message topic.
    pub direct_messages_topic_id: Option<String>,
    /// Anchor of a private chat topic, preserved across a resumed delivery.
    pub reply_to_message_id: Option<String>,
    pub dm_topic_reply_fallback: bool,
    pub dm_topic_created_for_send: bool,
    /// A preview edited in place must start as a normal Telegram message.
    pub expect_edits: bool,
    pub job_id: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) enum Topic {
    Thread(i64),
    Direct(i64),
}

#[derive(Clone, Copy)]
pub(super) struct Route {
    pub topic: Option<Topic>,
    pub anchor: Option<u64>,
}

fn thread_id(value: Option<&str>) -> Result<Option<i64>, SendError> {
    value
        .filter(|s| !s.is_empty())
        .map(|s| {
            strip(s).parse::<i64>().map_err(|_| {
                SendError::new(format!("invalid literal for int() with base 10: '{s}'"))
            })
        })
        .transpose()
}

fn message_id(value: Option<&str>) -> Option<u64> {
    let s = strip(value?);
    if s.bytes().all(|c| c.is_ascii_digit()) {
        return s.parse().ok().filter(|&id| id > 0);
    }
    None
}

impl Route {
    pub fn new(
        to: &Recipient,
        options: &Output,
        index: usize,
        count: usize,
    ) -> Result<Self, SendError> {
        let metadata = to.telegram.as_ref();
        let fallback = metadata.is_some_and(|v| v.dm_topic_reply_fallback);
        let direct = metadata.and_then(|v| v.direct_messages_topic_id.as_deref());
        let stored = message_id(metadata.and_then(|v| v.reply_to_message_id.as_deref()));
        let private = fallback
            && if direct.is_some() {
                stored.is_some()
            } else {
                to.thread_id.as_ref().is_some_and(|s| !s.is_empty())
                    && !metadata.is_some_and(|v| v.dm_topic_created_for_send)
            };
        let anchor = if options.reply_mode == ReplyMode::Off {
            None
        } else if private {
            Some(message_id(to.reply_to.as_deref()).or(stored).ok_or_else(|| SendError::new("Telegram DM topic delivery requires a reply anchor; refusing to send outside the requested topic"))?)
        } else if (count == 1 || options.anchor)
            && (index == 0 || options.reply_mode == ReplyMode::All)
        {
            message_id(to.reply_to.as_deref())
        } else {
            None
        };
        let topic = Self::topic(to, options, anchor.or(stored))?;
        Ok(Self { topic, anchor })
    }

    pub fn media(to: &Recipient, options: &Output) -> Result<Self, SendError> {
        Self::with_reply(to, options, to.reply_to.as_deref())
    }

    // Standalone controls carry only a private topic anchor from metadata.
    pub fn prompt(to: &Recipient, options: &Output) -> Result<Self, SendError> {
        Self::with_reply(to, options, None)
    }

    fn with_reply(
        to: &Recipient,
        options: &Output,
        reply: Option<&str>,
    ) -> Result<Self, SendError> {
        let metadata = to
            .telegram
            .as_ref()
            .filter(|v| v.dm_topic_reply_fallback && options.reply_mode != ReplyMode::Off);
        let anchor =
            message_id(reply).or_else(|| message_id(metadata?.reply_to_message_id.as_deref()));
        Ok(Self {
            topic: Self::topic(to, options, anchor)?,
            anchor,
        })
    }

    fn topic(
        to: &Recipient,
        options: &Output,
        anchor: Option<u64>,
    ) -> Result<Option<Topic>, SendError> {
        let metadata = to.telegram.as_ref();
        let direct = metadata.and_then(|v| v.direct_messages_topic_id.as_deref());
        let fallback = metadata.is_some_and(|v| v.dm_topic_reply_fallback);
        if !fallback && direct.is_some() {
            return thread_id(direct).map(|id| id.map(Topic::Direct));
        }
        let thread = thread_id(to.thread_id.as_deref().filter(|&s| s != "1"))?;
        if thread.is_none() && fallback && options.reply_mode != ReplyMode::Off && anchor.is_none()
        {
            return thread_id(direct).map(|id| id.map(Topic::Direct));
        }
        Ok(thread.map(Topic::Thread))
    }

    pub fn clear_topic(&mut self, chat: &str) {
        self.topic = None;
        if is_private(chat) {
            self.anchor = None;
        }
    }

    pub fn address(self, form: &mut Form) {
        match self.topic {
            Some(Topic::Thread(id)) => form.set("message_thread_id", id.to_string()),
            Some(Topic::Direct(id)) => form.set("direct_messages_topic_id", id.to_string()),
            None => (),
        }
    }

    pub fn reply(self, form: &mut Form) {
        if let Some(id) = self.anchor {
            form.set_json("reply_parameters", &json!({"message_id":id}));
        }
    }
}

impl Output {
    pub fn silence(&self, form: &mut Form, to: &Recipient) {
        let is_heard = to.notify == Some(true) || to.is_approval_prompt();
        if self.notify_all != Some(true) && !is_heard {
            form.set("disable_notification", "true");
        }
    }

    pub fn previews(&self, form: &mut Form) {
        if self.disable_previews {
            form.set_json("link_preview_options", &json!({"is_disabled":true}));
        }
    }
}
