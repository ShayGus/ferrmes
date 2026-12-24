//! The numbers of chats and messages (`telegram_ids.py` of Hermes), and what a send does when its topic is gone
//! (`telegram_dm_topic_send.py`).

use serde_json::{Map, Value};

use crate::gateway::{
    pattern::{Pattern, group},
    python::{integer, is_space, strip},
    rules::{
        Answer, Rule,
        macros::plain,
        values::{Dict, Tuple, is_true, to_text},
    },
};

static USERNAME: Pattern = Pattern::new("@[A-Za-z0-9_]{4,32}", "");
static TARGET: Pattern = Pattern::new(r"^\s*(-?\d+)(?::(\d+))?\s*$", "");
/// A topic of a private chat by its name. Only the number of a private chat is positive.
static NAMED_TOPIC: Pattern = Pattern::new(r"^\s*(\d+):([^:\s][^:]*?)\s*$", "");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.telegram_ids:normalize_telegram_chat_id",
        &[],
        |call, chat_id: Value| chat(&chat_id)?
    ),
    plain!(
        "plugins.platforms.telegram.telegram_ids:looks_like_telegram_username",
        &[],
        |call, chat_id: Value| is_username(&to_text(&chat_id)?)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_ids:parse_telegram_username_target",
        &[],
        |call, target_ref: Value| username(&to_text(&target_ref)?)
    ),
    Rule::plain(
        "plugins.platforms.telegram.telegram_ids:parse_send_target",
        &[],
        |call| Answer::of(&target(&call.get::<String>("ref")?)),
    ),
    Rule::plain(
        "plugins.platforms.telegram.telegram_ids:parse_telegram_message_id",
        &[],
        |call| {
            let value: Value = call.get("value")?;
            let is_long = value.as_str().is_some_and(|text| text.len() > 18);
            Answer::of(&message(&value)).filter(|_| !is_long)
        },
    ),
    plain!(
        "plugins.platforms.telegram.telegram_dm_topic_send:private_chat",
        &[],
        |call, chat_id: Value| is_private(&to_text(&chat_id)?)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_dm_topic_send:dead_topic_may_reroute",
        &[],
        |call, chat_id: Value, metadata: Option<Dict>| {
            may_leave_topic(
                &to_text(&chat_id)?,
                metadata.as_ref().map(|metadata| &metadata.0),
            )
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_dm_topic_send:dead_topic_retry_kwargs",
        &[],
        |call, kwargs: Dict| {
            let mut kwargs = kwargs.0;
            leave_topic(&mut kwargs)?;
            kwargs
        }
    ),
];

/// The chat as Telegram takes it: a number, or a name such as `@channel`.
pub(super) fn chat(id: &Value) -> Option<Value> {
    let text = to_text(id)?;
    let text = strip(&text);
    Some(integer(text).map_or_else(|| text.into(), Value::from))
}

pub(super) fn is_username(chat: &str) -> bool {
    USERNAME.fits(strip(chat)).is_some()
}

fn username(target: &str) -> Option<&str> {
    Some(strip(target)).filter(|target| is_username(target))
}

/// The chat and the topic of a target that a person or the agent wrote.
fn target(target: &str) -> Option<Tuple<(String, Option<String>)>> {
    let found = TARGET.fits(target).or_else(|| NAMED_TOPIC.fits(target));
    let items = match &found {
        Some(found) => (
            group(found, 1)?.to_owned(),
            group(found, 2).map(str::to_owned),
        ),
        None => (username(target)?.to_owned(), None),
    };
    Some(Tuple { items })
}

/// The number of a message, or `None` when the value names no message of Telegram.
pub(super) fn message(value: &Value) -> Option<i64> {
    let number = match value {
        Value::Number(number) if !number.is_f64() => number.as_i64(),
        Value::String(text) => {
            let text = strip(text);
            let is_number = text.bytes().all(|letter| letter.is_ascii_digit());
            text.parse().ok().filter(|_| is_number)
        }
        _ => None,
    };
    number.filter(|number| *number > 0)
}

/// Whether this is the chat with one person. A group has a number below zero.
pub(super) fn is_private(chat: &str) -> bool {
    integer(chat.trim_matches(is_space)).is_some_and(|number| number > 0)
}

/// Whether Telegram says that the topic takes no messages. `error` has small letters.
pub(super) fn is_topic_gone(chat: &str, error: &str) -> bool {
    const PRIVATE: [&str; 3] = ["topic_deleted", "topic not found", "direct_messages_topic"];
    error.contains("thread not found")
        || (is_private(chat) && PRIVATE.iter().any(|words| error.contains(words)))
}

/// Whether a message for a topic that is gone may go to the chat itself. A message for a named topic may not: its
/// sender makes the topic again.
pub(super) fn may_leave_topic(chat: &str, metadata: Option<&Map<String, Value>>) -> bool {
    let is_named = metadata
        .and_then(|metadata| metadata.get("telegram_dm_topic_created_for_send"))
        .is_some_and(is_true);
    is_private(chat) && !is_named
}

/// Takes the topic out of a send. In a private chat the answered message goes too, because it is in the topic.
/// `None` is a chat that only Python can read.
pub(super) fn leave_topic(send: &mut Map<String, Value>) -> Option<()> {
    let chat = to_text(send.get("chat_id").unwrap_or(&Value::Null))?;
    send.retain(|name, _| {
        !matches!(
            name.as_str(),
            "message_thread_id" | "direct_messages_topic_id"
        ) && (name != "reply_to_message_id" || !is_private(&chat))
    });
    Some(())
}
