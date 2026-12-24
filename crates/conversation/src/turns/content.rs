//! The text of a message, and what a chat keeps of it in the store.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{loose::to_text, python::strip, rules::values::is_true};

/// A message as the agent writes it: `role`, `content` and more.
pub(super) type Message = Map<String, Value>;

/// Before the JSON of a content that is no text.
const JSON_PREFIX: &str = "\0json:";

/// The field of a message, where a missing one is `None`.
pub(super) fn field<'a>(message: &'a Message, name: &str) -> &'a Value {
    message.get(name).unwrap_or(&Value::Null)
}

pub(super) fn is(message: &Message, name: &str, text: &str) -> bool {
    field(message, name) == text
}

pub(super) fn has(message: &Message, name: &str) -> bool {
    is_true(field(message, name))
}

/// Takes the memory of the agent out of a text: its block, its note and a mark that stands alone.
pub(crate) fn sanitize(text: &str) -> String {
    static MARKS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            r"(?i)<\s*memory-context\s*>[\s\S]*?</\s*memory-context\s*>",
            r"(?i)\[System note:\s*The following is recalled memory context,\s*NOT new user input\.\s*Treat as (?:informational background data|authoritative reference data[^\]]*)\.\]\s*",
            r"(?i)</?\s*memory-context\s*>",
        ]
        .map(crate::python::pattern)
    });
    let clean = |text: String, mark: &Regex| mark.replace_all(&text, "").into_owned();
    MARKS.iter().fold(text.to_owned(), clean)
}

/// Whether a part of a content is a picture or a sound.
fn is_media(part: &Value) -> bool {
    let kind = crate::loose::text(&part["type"]);
    let kind = strip(&kind).to_lowercase();
    matches!(
        kind.as_str(),
        "image" | "image_url" | "input_image" | "audio" | "input_audio"
    )
}

fn text_from_part(part: &Value) -> &str {
    match part {
        Value::String(text) => text,
        Value::Object(_) if !is_media(part) => {
            let names = [
                "text",
                "content",
                "input_text",
                "output_text",
                "summary_text",
            ];
            names
                .iter()
                .find_map(|name| part[*name].as_str())
                .unwrap_or_default()
        }
        _ => "",
    }
}

/// The text that a person can see in a content.
pub(crate) fn flatten(content: &Value, between: &str) -> String {
    match content {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts
                .iter()
                .map(text_from_part)
                .filter(|text| !text.is_empty());
            texts.collect::<Vec<_>>().join(between)
        }
        other => match text_from_part(other) {
            "" => to_text(other),
            text => text.to_owned(),
        },
    }
}

pub(crate) fn is_blank(content: &Value) -> bool {
    match content {
        Value::Null => true,
        Value::String(text) => strip(text).is_empty(),
        Value::Array(parts) => {
            let mut texts = parts.iter().filter(|part| part["type"] == "text");
            texts.all(|part| strip(part["text"].as_str().unwrap_or_default()).is_empty())
        }
        _ => false,
    }
}

/// The text of a part: the text itself, or the field `text`.
pub(super) fn part_text(part: &Value) -> Option<&str> {
    part.as_str().or_else(|| part["text"].as_str())
}

/// The same part with another text.
pub(super) fn with_text(part: &Value, text: &str) -> Value {
    let mut part = part.clone();
    match &mut part {
        Value::Object(fields) => {
            fields.insert("text".to_owned(), text.into());
            part
        }
        _ => text.into(),
    }
}

/// All text of a content, to look for a mark in it.
pub(super) fn all_text(content: &Value) -> String {
    match content {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts
                .iter()
                .filter_map(part_text)
                .filter(|text| !text.is_empty());
            texts.collect::<Vec<_>>().join("\n")
        }
        other => to_text(other),
    }
}

fn is_multimodal(value: &Value) -> bool {
    value["_multimodal"] == true && value["content"].is_array()
}

/// The result of a tool as a text.
pub(crate) fn summary_of_result(value: &Value) -> String {
    if let Value::String(text) = value {
        return text.clone();
    }
    if !is_multimodal(value) {
        return crate::python::json_dumps(value).unwrap_or_else(|_| to_text(value));
    }
    if is_true(&value["text_summary"]) {
        return to_text(&value["text_summary"]);
    }
    let parts = value["content"].as_array().into_iter().flatten();
    let texts = parts.filter(|part| part["type"] == "text");
    let texts: Vec<_> = texts
        .map(|part| part.get("text").map_or_default(to_text))
        .collect();
    if texts.is_empty() {
        "[multimodal tool result]".to_owned()
    } else {
        texts.join("\n")
    }
}

/// The content that the store keeps: only text. A picture and a sound leave a mark.
pub(crate) fn durable(content: &Value) -> Value {
    if is_multimodal(content) {
        return summary_of_result(content).into();
    }
    let Value::Array(parts) = content else {
        return content.clone();
    };
    let texts = parts
        .iter()
        .filter_map(|part| match part["type"].as_str()? {
            "text" => Some(part.get("text").map_or_default(to_text)),
            "image" | "image_url" | "input_image" => Some(picture_mark(part)),
            "audio" | "input_audio" => {
                Some("[audio omitted: not kept in saved history]".to_owned())
            }
            _ => None,
        });
    let texts: Vec<_> = texts.collect();
    if texts.is_empty() {
        Value::Null
    } else {
        texts.join("\n").into()
    }
}

fn picture_mark(part: &Value) -> String {
    let detail = Some(&part["detail"]).filter(|detail| is_true(detail));
    match detail.unwrap_or(&part["image_url"]["detail"]).as_str() {
        Some(detail @ ("low" | "high" | "auto")) => format!("[screenshot detail={detail}]"),
        _ => "[screenshot]".to_owned(),
    }
}

/// The content of a row of the store. A text that is no good JSON after the mark stays as it is, with `false`.
pub(crate) fn decoded(content: &Value) -> (Value, bool) {
    let Some(text) = content
        .as_str()
        .and_then(|text| text.strip_prefix(JSON_PREFIX))
    else {
        return (content.clone(), true);
    };
    match crate::python::parse(text) {
        Ok(value) => (value, true),
        Err(_) => (content.clone(), false),
    }
}

pub(super) fn is_encoded(text: &str) -> bool {
    text.starts_with(JSON_PREFIX)
}

/// The content of a message as the store gives it back, so that both can be compared.
pub(crate) fn comparable(message: &Message) -> Value {
    match durable(field(message, "content")) {
        Value::String(text) if is(message, "role", "user") || is(message, "role", "assistant") => {
            strip(&sanitize(&text)).into()
        }
        content => content,
    }
}

/// A message that the agent wrote only for itself. The store must not keep it.
pub(crate) fn is_scaffolding(message: &Value) -> bool {
    let flags = [
        "_empty_recovery_synthetic",
        "_empty_terminal_sentinel",
        "_thinking_prefill",
        "_verification_stop_synthetic",
        "_pre_verify_synthetic",
        "_kanban_stop_synthetic",
        "_dropped_toolcall_nudge",
    ];
    flags.iter().any(|flag| is_true(&message[*flag]))
}

/// The blocks that a provider gets in place of `content`.
#[derive(Clone, Copy)]
enum Replay {
    Anthropic,
    Bedrock,
}

const REPLAYS: [(&str, Replay); 2] = [
    ("anthropic_content_blocks", Replay::Anthropic),
    ("bedrock_content_blocks", Replay::Bedrock),
];

impl Replay {
    fn is_text(self, block: &Value) -> bool {
        match self {
            Self::Anthropic => block["type"] == "text",
            Self::Bedrock => block.get("text").is_some(),
        }
    }

    fn is_tool(self, block: &Value) -> bool {
        match self {
            Self::Anthropic => block["type"] == "tool_use",
            Self::Bedrock => block.get("toolUse").is_some(),
        }
    }

    fn text(self, text: &str) -> Value {
        match self {
            Self::Anthropic => json!({"type": "text", "text": text}),
            Self::Bedrock => json!({"text": text}),
        }
    }

    /// One block with the text in the place of the first one. The blocks of thoughts and tools keep their order.
    fn with_only(self, blocks: &[Value], text: &str) -> Vec<Value> {
        let first = blocks.iter().position(|block| self.is_text(block));
        let mut kept: Vec<_> = blocks
            .iter()
            .filter(|block| !self.is_text(block))
            .cloned()
            .collect();
        let place = first.or_else(|| kept.iter().position(|block| self.is_tool(block)));
        if !text.is_empty() {
            kept.insert(place.unwrap_or(kept.len()), self.text(text));
        }
        kept
    }

    /// The same blocks with a text before the first text and after the last one.
    fn with_around(self, blocks: &[Value], before: &str, after: &str) -> Vec<Value> {
        let mut blocks = blocks.to_vec();
        let first = blocks.iter().position(|block| self.is_text(block));
        let last = blocks.iter().rposition(|block| self.is_text(block));
        let (Some(first), Some(last)) = (first, last) else {
            let place = blocks.iter().position(|block| self.is_tool(block));
            let text = format!("{before}{after}");
            if !text.is_empty() {
                blocks.insert(place.unwrap_or(blocks.len()), self.text(&text));
            }
            return blocks;
        };
        let plain = |block: &Value| {
            let names = block.as_object()?.keys();
            let has_more = names
                .into_iter()
                .any(|name| name != "text" && !(name == "type" && matches!(self, Self::Anthropic)));
            block["text"]
                .as_str()
                .filter(|_| !has_more)
                .map(str::to_owned)
        };
        if !after.is_empty() {
            match plain(&blocks[last]) {
                Some(text) => blocks[last] = self.text(&format!("{text}{after}")),
                None => blocks.insert(last + 1, self.text(after)),
            }
        }
        if !before.is_empty() {
            match plain(&blocks[first]) {
                Some(text) => blocks[first] = self.text(&format!("{before}{text}")),
                None => blocks.insert(first, self.text(before)),
            }
        }
        blocks
    }
}

/// Takes away what a provider would get in place of a content that has changed.
pub(crate) fn drop_stale(message: &mut Message) {
    message.shift_remove("api_content");
    message.shift_remove("codex_message_items");
    let content = field(message, "content");
    let has_text = match content {
        Value::String(_) => true,
        Value::Array(parts) => !parts.iter().any(is_media),
        _ => false,
    };
    let text = if has_text {
        flatten(content, "\n")
    } else {
        String::new()
    };
    for (name, replay) in REPLAYS {
        let Some(Value::Array(blocks)) = message.get(name) else {
            continue;
        };
        if has_text {
            let blocks = replay.with_only(blocks, &text);
            message.insert(name.to_owned(), blocks.into());
        } else {
            message.shift_remove(name);
        }
    }
}

/// Puts a text that came around a content into what a provider gets.
pub(crate) fn carry_summary(message: &mut Message, before: &str, after: &str) {
    message.shift_remove("api_content");
    for (name, replay) in REPLAYS {
        if let Some(Value::Array(blocks)) = message.get(name) {
            let blocks = replay.with_around(blocks, before, after);
            message.insert(name.to_owned(), blocks.into());
        }
    }
    if let Some(Value::Array(items)) = message.get("codex_message_items") {
        match codex_items(items, before, after) {
            Some(items) => message.insert("codex_message_items".to_owned(), items.into()),
            None => message.shift_remove("codex_message_items"),
        };
    }
}

/// The same for the messages of Codex. An item that changes loses its `id`, because that names the old text.
fn codex_items(items: &[Value], before: &str, after: &str) -> Option<Vec<Value>> {
    let places = |item: &Value| -> Vec<usize> {
        if item["type"] != "message" || item["role"] != "assistant" {
            return Vec::new();
        }
        let is_text = |part: &Value| {
            (part["type"] == "output_text" || part["type"] == "text") && part["text"].is_string()
        };
        let parts = item["content"].as_array().into_iter().flatten().enumerate();
        parts
            .filter(|(_, part)| is_text(part))
            .map(|(place, _)| place)
            .collect()
    };
    let first = items.iter().position(|item| !places(item).is_empty())?;
    let last = items.iter().rposition(|item| !places(item).is_empty())?;
    let mut items = items.to_vec();
    for (index, text, is_start) in [(first, before, true), (last, after, false)] {
        let places = places(&items[index]);
        let place = if is_start {
            places.first()
        } else {
            places.last()
        };
        let Some(place) = place.filter(|_| !text.is_empty()) else {
            continue;
        };
        let part = &mut items[index]["content"][*place]["text"];
        let old = part.as_str().unwrap_or_default();
        *part = if is_start {
            format!("{text}{old}")
        } else {
            format!("{old}{text}")
        }
        .into();
        if let Some(item) = items[index].as_object_mut() {
            item.shift_remove("id");
        }
    }
    Some(items)
}
