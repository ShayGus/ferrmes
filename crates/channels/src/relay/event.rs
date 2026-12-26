//! Connector event decoding. Names and MIME types are matched to the URL,
//! including when the optional media list is missing or in a different order.
//! Hermes v1.0.8 `gateway/relay/ws_transport.py` (MIT, see `hermes/relay_LICENSE`).
//! commands.json is the pinned Slack command table and Discord hello manifest
//! from Hermes v1.0.8 under the same license.

use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{
    RelayIdentity,
    settings::{nonempty, text, truth},
};
use crate::{
    Attachment, ChatKind, MessageEvent, MessageKind, Platform, RawMessage, RelaySource,
    RepliedMessage, SessionSource,
    python::{is_whitespace, json_str, strip},
    text::first_characters,
};

#[derive(Deserialize)]
struct Commands {
    slack: Vec<String>,
    discord: Value,
}

#[expect(
    clippy::expect_used,
    reason = "The checked-in command tables are validated against the pinned Hermes manifest"
)]
static COMMANDS: LazyLock<Commands> = LazyLock::new(|| {
    serde_json::from_str(include_str!("commands.json")).expect("pinned relay command tables")
});

impl RelayIdentity {
    pub(super) fn hello(&self) -> Value {
        let mut frame = json!({"type":"hello","platform":self.platform,"botId":self.bot_id});
        if self.platform == "discord" {
            frame["command_manifest"] = COMMANDS.discord.clone();
        }
        frame
    }
}

#[cfg(feature = "test-kit")]
/// Convert the Slack parent command into the command or text seen by the gateway.
#[must_use]
pub fn slack_parent(input: &str, kind: MessageKind, config: &Value) -> (String, MessageKind) {
    normalize_slack(input, kind, config, None)
}

fn normalize_slack(
    input: &str,
    kind: MessageKind,
    config: &Value,
    gateway: Option<&dyn crate::Gateway>,
) -> (String, MessageKind) {
    let mut parts = strip(input).splitn(2, is_whitespace);
    if parts.next() != Some("/hermes") {
        return (input.to_owned(), kind);
    }
    let payload = strip(parts.next().unwrap_or_default());
    let command = payload.split(is_whitespace).next().unwrap_or_default();
    let line = if command.is_empty() {
        "/help".into()
    } else if COMMANDS
        .slack
        .binary_search_by(|c| c.as_str().cmp(command))
        .is_ok()
        || command == "verbose"
            && super::settings::flag(&config["display"]["tool_progress_command"], false)
        || command == "skills" && super::settings::flag(&config["skills"]["write_approval"], false)
        || gateway.is_some_and(|g| g.has_slack_plugin_command(command))
    {
        let rest = strip(&payload[command.len()..]);
        let name = if command == "compact" {
            "compress"
        } else {
            command
        };
        if rest.is_empty() {
            format!("/{name}")
        } else {
            format!("/{name} {rest}")
        }
    } else {
        payload.to_owned()
    };
    let kind = if line.starts_with('/') {
        MessageKind::Command
    } else {
        MessageKind::Text
    };
    (line, kind)
}

/// Describe the channel history attached by the relay.
#[must_use]
pub fn context(value: &Value) -> Option<String> {
    let mut lines = String::new();
    for row in value.as_array()? {
        let message = text(&row["text"]);
        if message.is_empty() {
            continue;
        }
        let src = &row["source"];
        if lines.is_empty() {
            lines.push_str("[Recent channel messages]");
        }
        lines.push('\n');
        if let Some(author) = first(&[&src["user_name"], &src["user_id"]]) {
            lines.push_str(&author);
            lines.push_str(": ");
        }
        lines.push_str(&message);
    }
    nonempty(&lines)
}

pub(super) fn clean_filename(name: &str) -> String {
    let name = name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !matches!(
                get_general_category(*c),
                GeneralCategory::Control | GeneralCategory::Format
            )
        })
        .collect::<String>();
    let name = strip(&name);
    if matches!(name, "" | "." | "..") {
        return String::new();
    }
    if name.chars().count() <= 255 {
        return name.to_owned();
    }
    let ext = name
        .rsplit_once('.')
        .filter(|(stem, ext)| !stem.is_empty() && ext.chars().count() <= 16)
        .map_or("", |(stem, _)| &name[stem.len()..]);
    format!("{}{ext}", first_characters(name, 255 - ext.chars().count()))
}

fn attachments(raw: &Value) -> Vec<Attachment> {
    let Some(urls) = raw["media_urls"].as_array() else {
        return Vec::new();
    };
    let media = raw["media"].as_array();
    let by_url = media
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let url = row["url"].as_str().filter(|url| !url.is_empty())?;
            Some((url, row))
        })
        .collect::<HashMap<_, _>>();
    let files: Vec<_> = urls
        .iter()
        .map(|url| {
            let url = url.as_str().unwrap_or_default();
            let row = by_url.get(url).copied().unwrap_or(&Value::Null);
            let mut file = Attachment::new(url, row["mime"].as_str().unwrap_or_default());
            file.original_name = nonempty(&clean_filename(
                row["filename"].as_str().unwrap_or_default(),
            ));
            file
        })
        .collect();
    if media.is_some_and(|items| !items.is_empty()) {
        let missing = files
            .iter()
            .filter(|file| file.media_type.is_empty())
            .count();
        if missing > 0 {
            tracing::debug!(target:super::SOCKET_LOG,
                "relay inbound: {missing}/{} media_urls had no matching media[] mime", files.len());
        }
    }
    files
}

pub(super) fn first(values: &[&Value]) -> Option<String> {
    values.iter().find(|v| truth(v)).map(|v| json_str(v))
}

pub(super) fn optional(value: &Value) -> Option<String> {
    (!value.is_null()).then(|| json_str(value))
}

pub(super) fn chat_kind(kind: &str) -> ChatKind {
    match strip(kind).to_lowercase().as_str() {
        "" => ChatKind::Ambiguous,
        "dm" | "private" | "direct" => ChatKind::Direct,
        "channel" => ChatKind::Channel,
        "thread" => ChatKind::Thread,
        "webhook" => ChatKind::Webhook,
        "forum" => ChatKind::Forum,
        "api" => ChatKind::Api,
        _ => ChatKind::Group,
    }
}

/// Decode the message type supplied by the connector.
#[must_use]
pub fn message_kind(kind: &Value) -> MessageKind {
    match kind.as_str() {
        Some("location") => MessageKind::Location,
        Some("photo") => MessageKind::Photo,
        Some("video") => MessageKind::Video,
        Some("audio") => MessageKind::Audio,
        Some("voice") => MessageKind::Voice,
        Some("document") => MessageKind::Document,
        Some("sticker") => MessageKind::Sticker,
        Some("command") => MessageKind::Command,
        _ => MessageKind::Text,
    }
}

fn source(src: &Value) -> SessionSource {
    let platform = src["platform"]
        .as_str()
        .and_then(Platform::from_name)
        .unwrap_or(Platform::Relay);
    let mut source = SessionSource::new(platform, text(&src["chat_id"]));
    source.chat_kind = src.get("chat_type").map_or(ChatKind::Direct, |v| {
        chat_kind(&optional(v).unwrap_or_default())
    });
    source.chat_name = optional(&src["chat_name"]);
    source.chat_topic = optional(&src["chat_topic"]);
    source.user_id = optional(&src["user_id"]);
    source.user_name = first(&[
        &src["user_display_name"],
        &src["user_name"],
        &src["user_handle"],
    ]);
    source.thread_id = optional(&src["thread_id"]);
    source.message_id = optional(&src["message_id"]);
    source.relay = Some(RelaySource {
        chat_type: match src.get("chat_type") {
            None => Some("dm".into()),
            Some(v) if truth(v) => optional(v),
            _ => None,
        },
        user_id_alt: optional(&src["user_id_alt"]),
        chat_id_alt: optional(&src["chat_id_alt"]),
        scope_id: optional(&src["scope_id"]),
        parent_chat_id: optional(&src["parent_chat_id"]),
        profile: optional(&src["profile"]),
        auto_thread_created: truth(&src["auto_thread_created"]),
        auto_thread_initial_name: optional(&src["auto_thread_initial_name"]),
        prospective_thread_id: optional(&src["prospective_thread_id"]),
    });
    source
}

/// Prompt answers are consumed before ordinary message admission.
pub(super) struct Incoming {
    pub event: MessageEvent,
    pub prompt: Option<(String, String)>,
}

/// A plain channel message can cross the test bridge. A prompt response
/// belongs to the interactive gateway and needs its own Python object.
#[cfg(feature = "test-kit")]
#[must_use]
pub fn relay_event(raw: &Value, config: &Value) -> Option<MessageEvent> {
    let incoming = Incoming::configured(raw, config);
    incoming
        .prompt
        .as_ref()
        .is_none_or(|(id, option)| id.is_empty() || option.is_empty())
        .then_some(incoming.event)
}

impl Incoming {
    #[cfg(test)]
    pub fn decode(raw: &Value) -> Self {
        Self::configured(raw, &Value::Null)
    }
    #[cfg(any(test, feature = "test-kit"))]
    pub fn configured(raw: &Value, config: &Value) -> Self {
        Self::from_wire(raw, config, None)
    }

    pub(super) fn from_wire(
        raw: &Value,
        config: &Value,
        gateway: Option<&dyn crate::Gateway>,
    ) -> Self {
        let source = source(&raw["source"]);
        let kind = message_kind(&raw["message_type"]);
        let input = text(&raw["text"]);
        let (input, kind) = if source.platform == Platform::Slack {
            normalize_slack(&input, kind, config, gateway)
        } else {
            (input, kind)
        };
        let mut event = MessageEvent::new(source, input, kind, RawMessage::None);
        event.message_id = text(&raw["message_id"]);
        let reply = &raw["reply_to"];
        if truth(reply) || !raw["reply_to_message_id"].is_null() {
            event.reply_to = Some(RepliedMessage {
                message_id: optional(&raw["reply_to_message_id"]),
                text: optional(&reply["text"]),
                author_name: optional(&reply["author"]),
                author_id: None,
                is_own: truth(&reply["is_own"]),
            });
        }
        event.channel_context = context(&raw["context"]);
        event.attachments = attachments(raw);
        Self {
            event,
            prompt: raw["prompt_response"].as_object().map(|_| {
                (
                    first(&[&raw["prompt_response"]["prompt_id"]]).unwrap_or_default(),
                    first(&[&raw["prompt_response"]["option_id"]]).unwrap_or_default(),
                )
            }),
        }
    }
}
