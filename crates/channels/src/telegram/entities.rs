//! Text displayed by Telegram differs from the address used for routing.
//! A hidden link belongs to the model's text, never to the mention check.

use std::borrow::Cow;
use std::ops::Range;

use frankenstein::types::{Message, MessageEntity, MessageEntityType as Type};
use serde_json::Value;

use crate::python::{is_whitespace, is_word, strip, strip_start};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Display,
    Context,
    Address,
}

fn masked(value: &Value) -> bool {
    matches!(
        value["type"].as_str(),
        Some("code" | "pre" | "url" | "link" | "text_link")
    )
}

fn inline(value: &Value, reading: Reading, depth: usize) -> String {
    if depth > 64 {
        return String::new();
    }
    match value {
        Value::String(text) => text.clone(),
        Value::Array(runs) => runs.iter().map(|v| inline(v, reading, depth + 1)).collect(),
        Value::Object(_) if reading == Reading::Address && masked(value) => "\u{fffc}".to_owned(),
        Value::Object(_) => {
            if let Some(body) = ["text", "children"]
                .into_iter()
                .map(|key| &value[key])
                .find(|v| !v.is_null())
            {
                let mut text = inline(body, reading, depth + 1);
                if reading == Reading::Display
                    && let Some(link) = value["url"]
                        .as_str()
                        .filter(|link| !link.is_empty() && *link != text)
                {
                    text.push_str(" (");
                    text.push_str(link);
                    text.push(')');
                }
                text
            } else {
                ["url", "expression", "alternative_text"]
                    .into_iter()
                    .find_map(|key| value[key].as_str().filter(|s| !s.is_empty()))
                    .unwrap_or_default()
                    .to_owned()
            }
        }
        _ => String::new(),
    }
}

fn lines(
    blocks: &[Value],
    reading: Reading,
    mut prefix: &str,
    depth: usize,
    output: &mut Vec<String>,
) {
    if depth > 64 {
        return;
    }
    for block in blocks.iter().filter(|v| v.is_object()) {
        if reading == Reading::Address && masked(block) {
            output.push(format!("{prefix}\u{fffc}"));
            prefix = "";
            continue;
        }
        for body in ["text", "summary", "expression"]
            .iter()
            .filter_map(|k| block.get(k))
        {
            output.push(format!("{prefix}{}", inline(body, reading, 0)));
            prefix = "";
        }
        if let Some(rows) = block["cells"].as_array() {
            for row in rows.iter().filter_map(Value::as_array) {
                let cells = row
                    .iter()
                    .filter(|v| v.is_object())
                    .map(|cell| inline(&cell["text"], reading, 0))
                    .collect::<Vec<_>>();
                output.push(cells.join(" | "));
            }
        }
        if let Some(items) = block["items"].as_array() {
            for item in items.iter().filter(|v| v.is_object()) {
                let label = item["label"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("-");
                let nested = item["blocks"]
                    .as_array()
                    .map_or(std::slice::from_ref(item), Vec::as_slice);
                lines(nested, reading, &format!("{label} "), depth + 1, output);
            }
        }
        if let Some(nested) = block["blocks"].as_array() {
            lines(nested, reading, prefix, depth + 1, output);
        }
    }
}

fn rich(message: &Value, reading: Reading) -> String {
    let mut result = Vec::new();
    if let Some(blocks) = message["rich_message"]["blocks"].as_array() {
        lines(blocks, reading, "", 0, &mut result);
    }
    strip(&result.join("\n")).to_owned()
}

/// Map only real scalar boundaries. An entity starting in the low half of
/// a surrogate would make Python's strict UTF-16 decode fail.
fn byte_at(text: &str, offset: usize) -> Option<usize> {
    let mut units = 0;
    for (index, c) in text.char_indices() {
        if units == offset {
            return Some(index);
        }
        units += c.len_utf16();
        if units > offset {
            return None;
        }
    }
    (units == offset).then_some(text.len())
}

fn span(text: &str, entity: &MessageEntity, shift: usize) -> Option<Range<usize>> {
    let start = usize::from(entity.offset).checked_sub(shift)?;
    let end = start + usize::from(entity.length);
    (end > start).then_some(byte_at(text, start)?..byte_at(text, end)?)
}

fn expanded(text: &str, entities: &[MessageEntity], shift: usize) -> String {
    let mut links = entities
        .iter()
        .filter(|e| e.type_field == Type::TextLink)
        .filter_map(|entity| {
            let url = strip(entity.url.as_deref()?);
            let range = span(text, entity, shift)?;
            if url.is_empty() || strip(&text[range.clone()]) == url {
                return None;
            }
            Some((range.start, range.end, url))
        })
        .collect::<Vec<_>>();
    links.sort_unstable();
    let mut result = text.to_owned();
    for (_, end, url) in links.into_iter().rev() {
        let suffix = format!(" ({url})");
        if !result[end..].starts_with(&suffix) {
            result.insert_str(end, &suffix);
        }
    }
    result
}

fn visible(message: &Message) -> (&str, &[MessageEntity]) {
    if let Some(text) = message.text.as_deref().filter(|s| !s.is_empty()) {
        (text, message.entities.as_deref().unwrap_or_default())
    } else {
        (
            message.caption.as_deref().unwrap_or_default(),
            message.caption_entities.as_deref().unwrap_or_default(),
        )
    }
}

pub(super) fn reply_text(message: &Message, raw: &Value) -> Option<String> {
    const PREFIX: &str = "Cronjob Response: ";
    let replied = message.reply_to_message.as_deref()?;
    let (source, entities) = visible(replied);
    if let Some(quote) = message.quote.as_deref().filter(|q| !q.text.is_empty()) {
        let offset = quote.position as usize;
        let matches = byte_at(source, offset).is_some_and(|i| source[i..].starts_with(&quote.text));
        let text = if matches {
            expanded(&quote.text, entities, offset)
        } else {
            quote.text.clone()
        };
        if source.starts_with(PREFIX) && !text.starts_with(PREFIX) {
            let header = source.lines().next().unwrap_or_default();
            return Some(format!("{header}\n…\n{text}"));
        }
        return Some(text);
    }
    let text = if source.is_empty() {
        rich(&raw["reply_to_message"], Reading::Display)
    } else {
        expanded(source, entities, 0)
    };
    (!text.is_empty()).then_some(text)
}

pub(super) struct Body<'a> {
    pub display: String,
    pub context: Cow<'a, str>,
    pub address: Cow<'a, str>,
    pub entities: &'a [MessageEntity],
}

impl<'a> Body<'a> {
    pub fn new(message: &'a Message, raw: &Value) -> Self {
        let (text, entities) = visible(message);
        if text.is_empty() {
            Self {
                display: rich(raw, Reading::Display),
                context: rich(raw, Reading::Context).into(),
                address: rich(raw, Reading::Address).into(),
                entities,
            }
        } else {
            Self {
                display: expanded(text, entities, 0),
                context: text.into(),
                address: text.into(),
                entities,
            }
        }
    }

    pub fn command(&self) -> bool {
        command_entity(self.entities)
    }
}

pub(super) fn command_entity(entities: &[MessageEntity]) -> bool {
    entities
        .first()
        .is_some_and(|e| e.type_field == Type::BotCommand && e.offset == 0)
}

#[derive(Clone)]
pub(super) struct Bot {
    pub id: u64,
    pub username: String,
}

impl Bot {
    pub fn new(id: u64, name: &str) -> Self {
        Self {
            id,
            username: name.trim_start_matches('@').to_ascii_lowercase(),
        }
    }

    pub fn observe(&mut self, message: &Message) {
        let replied = message
            .reply_to_message
            .as_deref()
            .and_then(|m| m.from.as_deref());
        for user in [message.from.as_deref(), replied].into_iter().flatten() {
            if user.id == self.id
                && let Some(name) = user.username.as_deref().filter(|s| !s.is_empty())
            {
                self.username = name.trim_start_matches('@').to_ascii_lowercase();
            }
        }
    }

    fn mine(&self, handle: &str) -> bool {
        !self.username.is_empty() && self.username.eq_ignore_ascii_case(handle)
    }

    fn at_start<'a>(&self, text: &'a str) -> Option<&'a str> {
        let after = text.strip_prefix('@')?;
        let (name, tail) = after.split_at_checked(self.username.len())?;
        if !self.mine(name) || tail.starts_with(is_word) {
            return None;
        }
        Some(strip_start(tail.trim_start_matches([',', ':', '-'])))
    }

    fn skip_prefix<'a>(&self, text: &'a str) -> &'a str {
        let mut after = strip_start(text);
        while let Some(tail) = self.at_start(after) {
            after = tail;
        }
        after
    }

    /// Telegram's menu emits `/command@Bot value`. Removing the handle
    /// must not join the command and its first argument.
    pub fn clean(&self, text: &str) -> String {
        if self.username.is_empty() {
            return text.to_owned();
        }
        let start = self.skip_prefix(text);
        if let Some((name, target, tail)) = command(start)
            && (target.is_empty() || self.mine(target))
            && is_separator(tail)
        {
            let rest = if target.is_empty() {
                tail.to_owned()
            } else {
                format!(" {}", strip_start(tail.trim_start_matches([',', ':', '-'])))
            };
            let stripped = strip_start(&rest);
            let mut command = String::from(name);
            command.push_str(&rest[..rest.len() - stripped.len()]);
            let body = self.skip_prefix(stripped);
            let mut kept = body;
            for (pos, _) in body.match_indices('@') {
                let suffix = self.skip_prefix(&body[pos..]);
                if suffix.is_empty()
                    || matches!(suffix.chars().next(), Some('-' | '–' | '—'))
                        && suffix
                            .trim_start_matches(['-', '–', '—'])
                            .starts_with(is_word)
                {
                    command.push_str(&body[..pos]);
                    kept = suffix;
                    break;
                }
            }
            command.push_str(kept);
            return strip(&command).to_owned();
        }
        // The legacy command form also accepts punctuation after our handle.
        if let Some((name, rest)) = simple_command(strip_start(text))
            && let Some(arguments) = self.at_start(rest)
        {
            let arguments = self.remove_handles(arguments);
            return if arguments.is_empty() {
                name.to_owned()
            } else {
                format!("{name} {arguments}")
            };
        }
        let result = self.remove_handles(text);
        if result.is_empty() {
            text.to_owned()
        } else {
            result
        }
    }

    fn remove_handles(&self, text: &str) -> String {
        let mut result = String::new();
        let mut rest = text;
        while let Some(pos) = rest.find('@') {
            result.push_str(&rest[..pos]);
            if let Some(tail) = self.at_start(&rest[pos..]) {
                rest = tail;
            } else {
                result.push('@');
                rest = &rest[pos + 1..];
            }
        }
        result.push_str(rest);
        strip(&result).to_owned()
    }
}

fn is_separator(value: &str) -> bool {
    value.is_empty() || value.starts_with(is_whitespace) || value.starts_with([',', ':', ';', '-'])
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn handle(input: &str) -> Option<(&str, &str)> {
    let text = input.strip_prefix('@')?;
    let end = text.find(|c| !name_char(c)).unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    ((2..=31).contains(&name.len()) && !rest.starts_with(is_word)).then_some((name, rest))
}

fn simple_command(input: &str) -> Option<(&str, &str)> {
    let text = input.strip_prefix('/')?;
    let len = text.find(|c| !name_char(c)).unwrap_or(text.len());
    (len != 0).then(|| input.split_at(len + 1))
}

fn command(input: &str) -> Option<(&str, &str, &str)> {
    let text = input.strip_prefix('/')?;
    let end = text
        .find(|c| !name_char(c) && c != '-')
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let (name, after) = input.split_at(end + 1);
    let (target, tail) = if let Some(raw) = after.strip_prefix('@') {
        let n = raw.find(|c| !name_char(c)).unwrap_or(raw.len()).min(32);
        raw.split_at(n)
    } else {
        ("", after)
    };
    Some((name, target, tail))
}

fn raw_handles(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.match_indices('@').filter_map(|(pos, _)| {
        if text[..pos].ends_with(|c| name_char(c) || matches!(c, '`' | '/')) {
            return None;
        }
        handle(&text[pos..]).map(|(name, _)| (pos, name))
    })
}

/// Only the visible text of rich blocks has no server-provided entity spans.
/// Telegram recognizes commands at a word's start, including punctuation after
/// the target, while paths and overlong commands are not commands.
fn rich_command(input: &str) -> Option<usize> {
    let (name, mut tail) = simple_command(input)?;
    if name.len() > 65 {
        return None;
    }
    if let Some(target) = tail.strip_prefix('@') {
        let length = target.find(|c| !name_char(c)).unwrap_or(target.len());
        if !(2..=32).contains(&length) {
            return None;
        }
        tail = &target[length..];
    }
    (!tail.starts_with(['@', '/', '\\'])).then_some(input.len() - tail.len())
}

/// Positions here are UTF-8 byte offsets, converted once for server entities.
struct Marker {
    range: Range<usize>,
    kind: Type,
    user: Option<u64>,
}

fn markers(body: &Body<'_>) -> Vec<Marker> {
    let text = body.address.as_ref();
    let mut items: Vec<_> = if matches!(body.address, Cow::Owned(_)) {
        let mentions = raw_handles(text).map(|(start, name)| Marker {
            range: start..start + name.len() + 1,
            kind: Type::Mention,
            user: None,
        });
        let commands = text.match_indices('/').filter_map(|(start, _)| {
            if start != 0 && !text[..start].ends_with(is_whitespace) {
                return None;
            }
            Some(Marker {
                range: start..start + rich_command(&text[start..])?,
                kind: Type::BotCommand,
                user: None,
            })
        });
        mentions.chain(commands).collect()
    } else {
        body.entities
            .iter()
            .filter_map(|entity| {
                let kind = entity.type_field;
                if !matches!(kind, Type::Mention | Type::TextMention | Type::BotCommand) {
                    return None;
                }
                Some(Marker {
                    range: span(text, entity, 0)?,
                    kind,
                    user: entity.user.as_ref().map(|user| user.id),
                })
            })
            .collect()
    };
    items.sort_by_key(|item| item.range.start);
    items
}

fn foreign_handle(name: &str) -> bool {
    (5..=32).contains(&name.len())
        && name.chars().all(name_char)
        && name.to_ascii_lowercase().ends_with("bot")
}

fn handle_from(kind: Type, text: &str) -> Option<&str> {
    match kind {
        Type::Mention => Some(strip(text).trim_start_matches('@')),
        Type::BotCommand => text.split_once('@').map(|(_, name)| strip(name)),
        _ => None,
    }
}

#[derive(Default, PartialEq, Eq)]
enum Other {
    #[default]
    None,
    Leading,
    Mentioned,
}

#[derive(Default)]
pub(super) struct Address {
    pub mentions_bot: bool,
    pub excludes_bot: bool,
    other: Other,
}

impl Address {
    pub fn names_others(&self) -> bool {
        self.other != Other::None
    }
    pub fn other_first(&self) -> bool {
        self.other == Other::Leading
    }

    pub fn new(bot: &Bot, body: &Body<'_>) -> Self {
        let raw = body.address.as_ref();
        let items = markers(body);
        // Formatting entities alone also disable entity-less handle detection.
        let fallback = body.entities.is_empty() && items.is_empty();
        let mut result = Self::default();
        let mut pos = raw.len() - strip_start(raw).len();
        let mut addressed = false;
        let mut ours = false;
        if fallback {
            ours = raw_handles(raw).any(|(_, name)| bot.mine(name));
            while pos < raw.len() {
                let start = &raw[pos..];
                let at = simple_command(start).map_or(start, |(_, rest)| rest);
                let Some((name, tail)) = handle(at) else {
                    break;
                };
                addressed |= foreign_handle(name) || bot.mine(name);
                pos = raw.len()
                    - tail
                        .trim_start_matches([' ', '\t', '\n', '\r', ',', ':', ';'])
                        .len();
            }
        } else {
            for item in &items {
                let range = &item.range;
                let name = handle_from(item.kind, &raw[range.clone()]);
                if name.is_some_and(|s| bot.mine(s)) {
                    ours = true;
                }
                if let Some(name) = name
                    && range.start == pos
                {
                    addressed |= foreign_handle(name) || bot.mine(name);
                    pos = raw.len()
                        - raw[range.end..]
                            .trim_start_matches([' ', '\t', '\n', '\r', ',', ':', ';'])
                            .len();
                }
                let other = match item.kind {
                    Type::Mention => name.is_some_and(|s| !s.is_empty() && !bot.mine(s)),
                    Type::TextMention => item.user.is_some_and(|id| {
                        result.mentions_bot |= id == bot.id;
                        id != bot.id
                    }),
                    _ => false,
                };
                if other {
                    result.mark_other(strip(&raw[..range.start]).is_empty());
                }
            }
        }
        result.mentions_bot |= ours;
        result.excludes_bot = !bot.username.is_empty()
            && (targets_elsewhere(bot, raw, (!fallback).then_some(items.as_slice()))
                || addressed && !ours);
        result
    }

    fn mark_other(&mut self, first: bool) {
        if first {
            self.other = Other::Leading;
        } else if self.other == Other::None {
            self.other = Other::Mentioned;
        }
    }
}

fn targets_elsewhere(bot: &Bot, raw: &str, entities: Option<&[Marker]>) -> bool {
    let start = bot.skip_prefix(raw);
    let Some((name, target, tail)) = command(start) else {
        return false;
    };
    if target.is_empty() || bot.mine(target) {
        return false;
    }
    let Some(entities) = entities else {
        return is_separator(tail);
    };
    if tail.starts_with(['/', '\\']) {
        return false;
    }
    entities.iter().any(|item| {
        item.kind == Type::BotCommand
            && item.range.start == raw.len() - start.len()
            && (item.range.len() == name.len() + 1 + target.len()
                || name.as_bytes().get(item.range.len()) == Some(&b'-'))
    })
}
