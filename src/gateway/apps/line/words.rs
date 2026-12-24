//! Texts in the form of LINE, and the persons, groups and rooms that may write to the bot.

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::{
        text::{length, strip_end, strip_start, text_of},
        things::say,
    },
    commands::{function, step::Step},
    pattern::{Pattern, group},
    python::{first_letters, is_true, json_dumps, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Set, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.line.adapter:strip_markdown_preserving_urls",
        &[],
        |call| Some(formatted(call.get("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:LineAdapter.format_message",
        &[],
        |call| Some(formatted(call.get("content")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:split_for_line",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(parts(&text.unwrap_or_default(), call.get("max_chars")?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:_text_message",
        &[],
        |call| Some(message(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:_text_messages",
        &[],
        |call| {
            let text: Option<String> = call.get("content")?;
            Some(messages(&text.unwrap_or_default()).into())
        },
    ),
    function!(
        "plugins.platforms.line.adapter:build_postback_button_message",
        |call| {
            let (text, label, id): (String, String, Value) = (
                call.get("text")?,
                call.get("button_label")?,
                call.get("request_id")?,
            );
            button(&Live::argument(&call, "request_id"), &text, &label, &id).await
        }
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:_is_system_bypass",
        &[],
        |call| {
            let text: Option<String> = call.get("content")?;
            Some(is_of_the_gateway(&text.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:_is_interim_send",
        &[],
        |call| {
            let text: Option<String> = call.get("content")?;
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            Some(is_on_the_way(&text.unwrap_or_default(), &metadata.unwrap_or_default()).into())
        },
    ),
    Rule::plain("plugins.platforms.line.adapter:_csv_set", &[], |call| {
        let text: Option<String> = call.get("value")?;
        let text = text.unwrap_or_default();
        let words = text.split(',').map(strip).filter(|word| !word.is_empty());
        let mut items: Vec<_> = words.map(ToOwned::to_owned).collect();
        items.sort();
        items.dedup();
        Answer::of(&Set {
            items,
            is_frozen: false,
        })
    }),
    Rule::plain(
        "plugins.platforms.line.adapter:_resolve_chat",
        &[],
        |call| {
            let (chat, kind) = place_of(&call.get("source")?);
            Some(json!({"$tuple": [chat, kind]}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:_allowed_for_source",
        &[],
        |call| {
            let lists = [
                call.get("user_ids")?,
                call.get("group_ids")?,
                call.get("room_ids")?,
            ];
            Some(may_write(&call.get("source")?, call.get("allow_all")?, &lists).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.line.adapter:LineAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Option<String> = call.get("chat_id")?;
            let chat = chat.unwrap_or_default();
            let kind = match chat.chars().next() {
                Some('C') => "group",
                Some('R') => "channel",
                _ => "dm",
            };
            Some(json!({"name": chat, "type": kind}).into())
        },
    ),
];

/// The most letters that the bot puts into one message.
const MOST: usize = 4500;
/// The most letters that LINE takes in one message.
const MOST_OF_LINE: usize = 5000;
/// The most messages in one call.
pub(super) const MOST_MESSAGES: usize = 5;

fn formatted(text: Option<String>) -> Option<String> {
    text.map(|text| without_marks(&text))
}

/// The text without the marks of Markdown, which LINE shows as signs. Code and addresses stay.
fn without_marks(text: &str) -> String {
    static CODE: Pattern = Pattern::new(r"```[a-zA-Z0-9_+-]*\n?(.*?)```", "s");
    static WORD: Pattern = Pattern::new("`([^`]+)`", "");
    static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\((https?://[^\s)]+)\)", "");
    static BOLD: Pattern = Pattern::new(r"\*\*(.+?)\*\*", "");
    static SLANTED: Pattern = Pattern::new(r"(?<!\*)\*(?!\s)(.+?)(?<!\s)\*(?!\*)", "");
    static TITLE: Pattern = Pattern::new(r"^#{1,6}\s+", "m");
    static POINT: Pattern = Pattern::new(r"^[\s]*[-*+]\s+", "m");
    let text = CODE.replace(text, |found| {
        let inside = group(found, 1).unwrap_or_default();
        inside.trim_end_matches('\n').to_owned()
    });
    let text = WORD.replace(&text, |found| found[1].to_owned());
    let text = LINK.replace(&text, |found| format!("{} ({})", &found[1], &found[2]));
    let text = BOLD.replace(&text, |found| found[1].to_owned());
    let text = SLANTED.replace(&text, |found| found[1].to_owned());
    let text = TITLE.remove(&text);
    POINT.replace(&text, |_| "• ".to_owned())
}

/// Cuts a text into at most five messages. A longer text ends with `…`.
fn parts(text: &str, most: usize) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut rest = text;
    while parts.len() < MOST_MESSAGES
        && let Some((end, _)) = rest.char_indices().nth(most)
    {
        let head = &rest[..end];
        let cuts = ["\n\n", "\n", " "].map(|sign| head.rfind(sign));
        let is_late = |cut: &usize| length(&head[..*cut]) >= most / 2;
        let cut = cuts.into_iter().flatten().find(is_late).or(cuts[2]);
        let cut = cut.filter(|cut| *cut > 0).unwrap_or(end);
        parts.push(strip_end(&rest[..cut]).to_owned());
        rest = strip_start(&rest[cut..]);
    }
    if rest.is_empty() {
        return parts;
    }
    if parts.len() < MOST_MESSAGES {
        parts.push(rest.to_owned());
    } else if let Some(last) = parts.last_mut() {
        *last = format!(
            "{}…",
            strip_end(first_letters(last, most.saturating_sub(1)))
        );
    }
    parts
}

pub(super) fn message(text: &str) -> Value {
    let text = if length(text) > MOST_OF_LINE {
        format!("{}…", first_letters(text, MOST_OF_LINE - 1))
    } else {
        text.to_owned()
    };
    json!({"type": "text", "text": text})
}

/// The messages for a text of the agent.
pub(super) fn messages(text: &str) -> Vec<Value> {
    let parts = parts(&without_marks(text), MOST);
    parts.iter().map(|part| message(part)).collect()
}

/// The message with the button for a late answer. A person can press it also when other messages came after it.
async fn button(any: &Live<'_>, text: &str, label: &str, id: &Value) -> Step<Value> {
    let cut = |most: usize| {
        if length(text) > most {
            format!("{}...", first_letters(text, most - 3))
        } else {
            text.to_owned()
        }
    };
    let usual;
    let label = if label.is_empty() {
        usual = say(any, "platform.line.pending.button_label", json!({})).await?;
        &usual
    } else {
        label
    };
    let data = json_dumps(&json!({"action": "show_response", "request_id": id}))
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let action = json!({
        "type": "postback", "label": first_letters(label, 20), "data": data, "displayText": first_letters(label, 300),
    });
    Ok(json!({
        "type": "template", "altText": cut(400),
        "template": {"type": "buttons", "text": cut(160), "actions": [action]},
    }))
}

/// Whether the gateway wrote the text itself, for example that it waits. Such a text starts with one of these signs in
/// each language.
fn is_of_the_gateway(text: &str) -> bool {
    ["⚡", "⏳", "⏩", "💾"]
        .iter()
        .any(|sign| text.starts_with(sign))
}

/// Whether the text is no answer, but news about the work of the agent.
pub(super) fn is_on_the_way(text: &str, metadata: &Map<String, Value>) -> bool {
    metadata.get("_interim_send").is_some_and(is_true) || is_of_the_gateway(text)
}

/// The chat of an event and its kind.
pub(super) fn place_of(source: &Value) -> (Value, &'static str) {
    let (key, kind) = match source["type"].as_str() {
        Some("group") => ("groupId", "group"),
        Some("room") => ("roomId", "room"),
        Some("user") => ("userId", "dm"),
        _ => return ("".into(), "dm"),
    };
    let chat = source.get(key).cloned();
    (chat.unwrap_or_else(|| "".into()), kind)
}

/// Whether the bot may answer. `lists` has the known persons, groups and rooms.
pub(super) fn may_write(source: &Value, is_open: bool, lists: &[Value; 3]) -> bool {
    if is_open {
        return true;
    }
    let (chat, kind) = place_of(source);
    let list = match kind {
        "dm" => &lists[0],
        "group" => &lists[1],
        _ => &lists[2],
    };
    !text_of(Some(&chat)).is_empty() && members(list).is_some_and(|known| known.contains(&chat))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from the functions of Hermes with the same texts.
    #[test]
    fn a_long_text_becomes_five_messages() {
        let text = "aaaa bbbb cccc dddd eeee ffff gggg hhhh";
        assert_eq!(parts(text, 6), ["aaaa", "bbbb", "cccc", "dddd", "eeee…"]);
        assert_eq!(parts("one\n\ntwo three", 10), ["one\n\ntwo", "three"]);
        assert_eq!(parts("abcdefghijkl", 5), ["abcde", "fghij", "kl"]);
    }

    #[test]
    fn marks_go_away_and_addresses_stay() {
        assert_eq!(
            without_marks("# Title\n- **one** [a](https://b.c)\n```sh\nls\n```\n* `x` *y*"),
            "Title\n• one a (https://b.c)\nls\n• x y"
        );
    }
}
