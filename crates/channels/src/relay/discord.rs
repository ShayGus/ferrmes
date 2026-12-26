//! Normalization of connector-forwarded Discord interactions.
//! Hermes v1.0.8 `gateway/relay/adapter_discord_interaction.py` (MIT, see `hermes/relay_LICENSE`).

use super::{
    event::{Incoming, first, optional},
    settings::{nonempty, text, truth},
};
use crate::{
    ChatKind, MessageEvent, MessageKind, Platform, RawMessage, RelaySource, SessionSource,
    python::{json_str, strip},
};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use serde_json::Value;

pub(super) fn interaction(forward: &Value) -> Option<Incoming> {
    if forward["platform"] != "discord" {
        return None;
    }
    let encoded = forward["bodyB64"]
        .as_str()?
        .as_bytes()
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        .collect::<Vec<_>>();
    let data = BASE64_STANDARD.decode(encoded).ok()?;
    let payload: Value = serde_json::from_slice(&data).ok()?;
    if !payload.is_object() {
        return None;
    }
    let kind = payload["type"].as_i64();
    let data = &payload["data"];
    let (line, kind, prompt) = match kind {
        Some(2) => command(data),
        Some(3) => {
            let id = text(&data["custom_id"]);
            if let Some((prompt, option)) = prompt_option(&id) {
                (
                    format!("/{option}"),
                    MessageKind::Command,
                    Some((prompt.to_owned(), option.to_owned())),
                )
            } else {
                (id, MessageKind::Text, None)
            }
        }
        Some(5) => (modal(data), MessageKind::Text, None),
        _ => (String::new(), MessageKind::Text, None),
    };
    let src = source(&payload, forward);
    let mut event = MessageEvent::new(src, line, kind, RawMessage::None);
    // The adapter stamps the source message id only on admitted interactions.
    event.message_id.clear();
    Some(Incoming { event, prompt })
}

fn source(payload: &Value, forward: &Value) -> SessionSource {
    let member = &payload["member"];
    let user = if truth(&member["user"]) {
        &member["user"]
    } else {
        &payload["user"]
    };
    let channel = &payload["channel"];
    let guild = first(&[&payload["guild_id"]]);
    let thread = guild.is_some() && matches!(channel["type"].as_i64(), Some(10..=12));
    let mut source = SessionSource::new(Platform::Discord, text(&payload["channel_id"]));
    source.chat_kind = if thread {
        ChatKind::Thread
    } else if guild.is_some() {
        ChatKind::Group
    } else {
        ChatKind::Direct
    };
    source.thread_id = thread.then(|| source.chat_id.clone());
    source.user_id = first(&[&user["id"]]);
    source.user_name = first(&[&member["nick"], &user["global_name"], &user["username"]]);
    source.message_id = first(&[&payload["id"]]);
    source.relay = Some(RelaySource {
        chat_type: Some(source.chat_kind.as_str().into()),
        scope_id: guild,
        parent_chat_id: if thread {
            first(&[&channel["parent_id"]])
        } else {
            None
        },
        profile: optional(&forward["profile"]),
        ..RelaySource::default()
    });
    source
}

fn command(data: &Value) -> (String, MessageKind, Option<(String, String)>) {
    let name = text(&data["name"]);
    let name = name.trim_end_matches('/');
    if name.is_empty() {
        return (String::new(), MessageKind::Text, None);
    }
    let mut parts = vec![format!("/{name}")];
    options(&data["options"], &mut parts);
    (
        strip(&parts.join(" ")).to_owned(),
        MessageKind::Command,
        None,
    )
}

fn options(input: &Value, parts: &mut Vec<String>) {
    for option in input.as_array().into_iter().flatten() {
        if matches!(option["type"].as_i64(), Some(1 | 2)) {
            if let Some(name) = nonempty(strip(&text(&option["name"]))) {
                parts.push(name);
            }
            options(&option["options"], parts);
        } else if let Some(value) = optional(&option["value"])
            && let Some(text) = nonempty(strip(&value))
        {
            parts.push(text);
        }
    }
}

fn modal(data: &Value) -> String {
    let mut lines = vec![text(&data["custom_id"])];
    let mut stack = data["components"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .collect::<Vec<_>>();
    while let Some(entry) = stack.pop() {
        if truth(&entry["components"]) {
            stack.extend(entry["components"].as_array().into_iter().flatten().rev());
        } else if truth(&entry["component"]) {
            stack.push(&entry["component"]);
        }
        let value = entry.get("value").unwrap_or(&entry["values"]);
        let rendered = match value {
            Value::Array(rows) => rows.iter().map(json_str).collect::<Vec<_>>().join(", "),
            Value::Null => continue,
            value => json_str(value),
        };
        if !strip(&rendered).is_empty() {
            lines.push(format!("{}: {rendered}", text(&entry["custom_id"])));
        }
    }
    strip(&lines.join("\n")).to_owned()
}

fn prompt_option(token: &str) -> Option<(&str, &str)> {
    let mut parts = token.split(':');
    let valid = |part: &str| {
        (1..=32).contains(&part.len())
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    };
    let prefix = parts.next()?;
    let prompt = parts.next()?;
    if prefix != "hp1" || !valid(prompt) {
        return None;
    }
    let option = parts.next()?;
    (valid(option) && parts.next().is_none()).then_some((prompt, option))
}
