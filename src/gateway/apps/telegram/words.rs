//! The text of a message, and what Telegram found in it (`telegram_entities.py` of Hermes).
//!
//! A link with its own words arrives as these words and an entity with the address. The agent sees only the text, so
//! the address goes into it. A long message can have an empty text, and then its words are in the blocks of a rich
//! message.

use serde_json::{Map, Value};

use super::{
    Done,
    message::{Message, fields, kind, needs},
};
use crate::gateway::{
    delivery::python_text::lines,
    pattern::{Pattern, place},
    python::{self, strip},
    rules::{
        Rule,
        macros::{flow, for_python},
        values::{Truth, is_true, to_text},
    },
};

/// Parts of a rich message that are deeper than this do not count. Real messages have only some levels.
const MOST_DEPTH: usize = 64;
/// It stands for a code or a link, so that a name in it wakes no bot.
const HIDDEN: &str = "\u{fffc}";
/// The first words of a report of a timed job.
const REPORT: &str = "Cronjob Response: ";

static MENTION: Pattern = Pattern::new(r"(?<![A-Za-z0-9_`/])@[A-Za-z0-9_]{2,31}\b", "");
static COMMAND: Pattern = Pattern::new(
    r"(?<!\S)/[A-Za-z0-9_]{1,64}(?:@[A-Za-z0-9_]{2,32})?(?![A-Za-z0-9_@/\\])",
    "",
);

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.telegram_entities:_code_point_index` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:_expand_quote_links` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:_rich_addressing_entities` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:_rich_inline` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:_rich_lines` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:_utf16_length` of Hermes
/// - `plugins.platforms.telegram.telegram_entities:addressing_sources` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_entities:rich_message_text",
        fields!(".message.", "rich_message", "api_kwargs"),
        |call, skip_code: Truth, urls: Option<Truth>| async {
            let view = match (skip_code.0, urls.map_or(!skip_code.0, |urls| urls.0)) {
                (false, true) => View::Whole,
                (false, false) => View::WithoutAddresses,
                (true, false) => View::ToFindNames,
                (true, true) => return Err(for_python()),
            };
            Ok(rich(&Message::new(call, ".message.").rich()?, view))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_entities:addressing_text",
        fields!(".message.", words),
        |call| async { Message::new(call, ".message.").written_text() }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_entities:expand_link_entities",
        fields!(".message.", words),
        |call| async { Message::new(call, ".message.").whole_text() }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_entities:expand_quote_link_entities",
        needs!(
            fields!(".quote.", "text", "position"),
            fields!(".replied.", words)
        ),
        |call| async {
            let quote = Message::new(call, ".quote.");
            quoted(&quote, &Message::new(call, ".replied."))
        }
    ),
];

/// Something that Telegram found in a text: a name, a command, a link and others. The place and the length are units of
/// UTF-16.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entity {
    pub(super) kind: String,
    pub(super) start: i64,
    pub(super) length: i64,
    url: Option<String>,
    /// The number of the person, for a name of a person without a `@` name.
    pub(super) person: Value,
}

impl Entity {
    /// Reads the fields that Python sent, see `message::fields`.
    pub(super) fn read(fields: &Value) -> Done<Self> {
        let number = |name: &str, default: i64| match fields.get(name) {
            None => Ok(default),
            Some(value) => value.as_i64().ok_or_else(for_python),
        };
        let url = fields.get("url").and_then(Value::as_str);
        Ok(Self {
            kind: kind(fields.get("type"))?,
            start: number("offset", -1)?,
            length: number("length", 0)?,
            url: url.map(|url| strip(url).to_owned()),
            person: fields.get("user.id").cloned().unwrap_or_default(),
        })
    }

    /// An entity of any kind.
    pub(super) const fn at(start: i64, length: i64) -> Self {
        Self {
            kind: String::new(),
            start,
            length,
            url: None,
            person: Value::Null,
        }
    }

    pub(super) const fn end(&self) -> i64 {
        self.start.saturating_add(self.length)
    }

    const fn has_place(&self) -> bool {
        self.start >= 0 && self.length > 0
    }

    /// The part of the text. `None` means that the entity has no good place.
    pub(super) fn part<'t>(&self, text: &'t str) -> Option<&'t str> {
        if !self.has_place() {
            return None;
        }
        let places = byte(text, self.start).zip(byte(text, self.end()));
        Some(places.map_or("", |(start, end)| &text[start..end]))
    }
}

/// The length of a text for Telegram.
pub(super) fn units(text: &str) -> i64 {
    let count = text.chars().map(char::len_utf16).sum::<usize>();
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// The byte at a place of Telegram. A place after the end is the end. `None` is a place inside a letter.
pub(super) fn byte(text: &str, place: i64) -> Option<usize> {
    let mut rest = usize::try_from(place).ok()?;
    for (byte, letter) in text.char_indices() {
        if rest == 0 {
            return Some(byte);
        }
        rest = rest.checked_sub(letter.len_utf16())?;
    }
    Some(text.len())
}

/// What the reader of a rich message wants to see.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    /// All words, with the addresses of the links.
    Whole,
    WithoutAddresses,
    /// Without the addresses, and with a sign in the place of each code and each link.
    ToFindNames,
}

/// Whether the value has only the parts that JSON has.
pub(super) fn is_plain(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(is_plain),
        Value::Object(items) => items
            .iter()
            .all(|(name, item)| !name.starts_with('$') && is_plain(item)),
        _ => true,
    }
}

fn hides(view: View, thing: &Map<String, Value>) -> bool {
    const HIDES: [&str; 5] = ["code", "pre", "url", "link", "text_link"];
    let kind = thing.get("type").and_then(Value::as_str);
    view == View::ToFindNames && kind.is_some_and(|kind| HIDES.contains(&kind))
}

/// `str(value or ...)` for the first of these fields that is there.
fn first_text(thing: &Map<String, Value>, names: &[&str]) -> Option<String> {
    let mut values = names.iter().filter_map(|name| thing.get(*name));
    values
        .find(|value| is_true(value))
        .map(|value| to_text(value).unwrap_or_else(|| python::repr(value)))
}

/// The words of a text with forms: a text, a list of parts, or a part with its own text.
fn inline(value: &Value, view: View, depth: usize) -> String {
    if depth > MOST_DEPTH {
        return String::new();
    }
    let part = match value {
        Value::String(text) => return text.clone(),
        Value::Array(parts) => {
            let parts = parts.iter().map(|part| inline(part, view, depth + 1));
            return parts.collect();
        }
        Value::Object(part) => part,
        _ => return String::new(),
    };
    if hides(view, part) {
        return HIDDEN.to_owned();
    }
    let mut content = ["text", "children"]
        .iter()
        .filter_map(|name| part.get(*name));
    let Some(content) = content.find(|content| !content.is_null()) else {
        return first_text(part, &["url", "expression", "alternative_text"]).unwrap_or_default();
    };
    let text = inline(content, view, depth + 1);
    let url = part.get("url").and_then(Value::as_str);
    match url.filter(|url| view == View::Whole && !url.is_empty() && *url != text) {
        Some(url) => format!("{text} ({url})"),
        None => text,
    }
}

/// The lines of the blocks: one for each paragraph and for each row of a table. `before` goes to the first one.
fn block_lines(blocks: &Value, before: &str, view: View, depth: usize) -> Vec<String> {
    let mut all = Vec::new();
    if depth > MOST_DEPTH {
        return all;
    }
    let mut before = before.to_owned();
    let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    for block in list(Some(blocks)) {
        let Value::Object(block) = block else {
            continue;
        };
        if hides(view, &block) {
            all.push(std::mem::take(&mut before) + HIDDEN);
            continue;
        }
        for text in ["text", "summary", "expression"]
            .iter()
            .filter_map(|name| block.get(*name))
        {
            all.push(std::mem::take(&mut before) + &inline(text, view, 0));
        }
        for row in list(block.get("cells")) {
            let Value::Array(row) = row else {
                continue;
            };
            let cells = row.iter().filter_map(Value::as_object);
            let cells = cells.map(|cell| inline(cell.get("text").unwrap_or(&Value::Null), view, 0));
            all.push(cells.collect::<Vec<_>>().join(" | "));
        }
        for item in list(block.get("items")) {
            let Value::Object(content) = &item else {
                continue;
            };
            let label = first_text(content, &["label"]).unwrap_or_else(|| "-".to_owned());
            let blocks = content
                .get("blocks")
                .filter(|blocks| is_true(blocks))
                .cloned();
            let blocks = blocks.unwrap_or_else(|| vec![item.clone()].into());
            all.extend(block_lines(&blocks, &format!("{label} "), view, depth + 1));
        }
        if let Some(blocks) = block.get("blocks").filter(|blocks| is_true(blocks)) {
            all.extend(block_lines(blocks, &before, view, depth + 1));
        }
    }
    all
}

/// The words of a rich message, or an empty text when there is none.
pub(super) fn rich(message: &Value, view: View) -> String {
    let blocks = message.get("blocks").unwrap_or(&Value::Null);
    strip(&block_lines(blocks, "", view, 0).join("\n")).to_owned()
}

/// The names and the commands in a rich message. Telegram finds them only in a plain text.
pub(super) fn names_and_commands(text: &str) -> Vec<Entity> {
    let find = |kind: &str, pattern: &Pattern| {
        let found = pattern.all(text).map(|found| {
            let place = place(&found);
            Entity {
                kind: kind.to_owned(),
                start: units(&text[..place.start]),
                length: units(&text[place]),
                url: None,
                person: Value::Null,
            }
        });
        found.collect::<Vec<_>>()
    };
    let mut all = find("bot_command", &COMMAND);
    all.extend(find("mention", &MENTION));
    all.sort_by_key(|entity| entity.start);
    all
}

/// The text with the address of each hidden link after its words.
pub(super) fn with_links(text: &str, entities: &[Entity]) -> String {
    let most = units(text);
    let link = |entity: &Entity| {
        let url = entity.url.as_deref().filter(|url| !url.is_empty())?;
        if entity.kind != "text_link" || !entity.has_place() || entity.end() > most {
            return None;
        }
        let (start, end) = (byte(text, entity.start)?, byte(text, entity.end())?);
        (strip(text.get(start..end)?) != url).then(|| (start, end, url.to_owned()))
    };
    let mut links: Vec<_> = entities.iter().filter_map(link).collect();
    links.sort_unstable();
    let mut result = text.to_owned();
    for (_, end, url) in links.into_iter().rev() {
        let shown = format!(" ({url})");
        if !result[end..].starts_with(&shown) {
            result.insert_str(end, &shown);
        }
    }
    result
}

/// The part of a message that a person marked for the answer, with the addresses of its links. A part of a report of a
/// timed job gets the first line of the report, so that the agent does not take it for a wish of the person.
pub(super) fn quoted(quote: &Message<'_>, answered: &Message<'_>) -> Done<String> {
    let source = match answered.text("text")? {
        text if text.is_empty() => answered.text("caption")?,
        text => text,
    };
    let text = quote_with_links(quote, answered)?;
    if text.is_empty() || !source.starts_with(REPORT) || text.starts_with(REPORT) {
        return Ok(text);
    }
    let first = lines(&source).first().copied().unwrap_or_default();
    Ok(format!("{first}\n…\n{text}"))
}

/// Telegram takes the links out of the marked part. So they come from the whole message, when the place is exact.
fn quote_with_links(quote: &Message<'_>, answered: &Message<'_>) -> Done<String> {
    let text = quote.text("text")?;
    if text.is_empty() {
        return Ok(text);
    }
    let (source, entities) = match answered.text("text")? {
        source if source.is_empty() => (answered.text("caption")?, "caption_entities"),
        source => (source, "entities"),
    };
    let entities = answered.entities(entities)?;
    let position = match quote.get("position")? {
        Value::Null => -1,
        position => position.as_i64().ok_or_else(for_python)?,
    };
    let start = byte(&source, position).filter(|_| position <= units(&source));
    if entities.is_empty() || !start.is_some_and(|start| source[start..].starts_with(&text)) {
        return Ok(text);
    }
    let end = position + units(&text);
    let inside = entities
        .into_iter()
        .filter(|entity| position <= entity.start && entity.end() <= end);
    let moved = inside.map(|entity| Entity {
        start: entity.start - position,
        ..entity
    });
    Ok(with_links(&text, &moved.collect::<Vec<_>>()))
}
