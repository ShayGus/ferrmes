//! What an error of a chat app means: whether the chat is gone, and when to send a message again.
//!
//! The rules come from the part "send errors" of `gateway/platforms/base.py` of Hermes and from
//! `gateway/delivery_ledger.py`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::{Result, python_text::strip, values::Text};
use crate::gateway::{
    python::pattern,
    rules::{Call, Rule, live::Live, values::AnyText},
};

const BACKOFF: &str = ":_RETRY_BACKOFF_SECONDS";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:_error_blob",
        &[],
        |call, error_text: Option<String>| words(call, error_text)
    ),
    flow!(
        "gateway.platforms.base:classify_send_error",
        &[],
        |call, error_text: Option<String>| async {
            Ok(Kind::of(&words(call, error_text).await?).name())
        }
    ),
    flow!(
        "gateway.platforms.base:is_chat_level_not_found",
        &[],
        |call, error_text: Option<String>| async {
            Ok(is_chat_missing(&words(call, error_text).await?))
        }
    ),
    plain!(
        "gateway.dead_targets:_normalize",
        &[],
        |_call, platform: String, chat_id: Text| target(&platform, &chat_id.0)
    ),
    plain!(
        "gateway.dead_targets:classify_dead_error",
        &[],
        |_call, error_text: Option<String>| {
            is_chat_gone(&error_text.unwrap_or_default()).map(Kind::name)
        }
    ),
    plain!(
        "gateway.delivery_ledger:_raw_flood_wait",
        &[],
        |_call, text: Option<String>| told_wait(&text.unwrap_or_default())
    ),
    plain!(
        "gateway.delivery_ledger:is_reconnect_only",
        &[],
        |_call, error: AnyText| waits_for_connection(&error.0)
    ),
    plain!(
        "gateway.delivery_ledger:is_flood_error",
        &[],
        |_call, error: AnyText| is_flood(&error.0)
    ),
    plain!(
        "gateway.delivery_ledger:flood_wait_seconds",
        &[],
        |_call, error: AnyText, default: f64| flood_wait(&error.0, default)
    ),
    plain!(
        "gateway.delivery_ledger:flood_retry_delay",
        &[],
        |_call, seconds: Value| number(&seconds)
            .map_or(FLOOD_WAIT, |wait| wait.clamp(0.0, LONGEST_TIMER))
            + TIMER_SLACK
    ),
    plain!(
        "gateway.delivery_ledger:_failed_stamp",
        &[],
        |_call, updated_at: Value| number(&updated_at).unwrap_or_default()
    ),
    plain!(
        "gateway.delivery_ledger:flood_not_before",
        &[],
        |_call, updated_at: Value, last_error: AnyText| {
            number(&updated_at).unwrap_or_default() + flood_wait(&last_error.0, FLOOD_WAIT)
        }
    ),
    plain!(
        "gateway.delivery_ledger:retry_not_before",
        &[BACKOFF],
        |call, updated_at: Value, last_error: AnyText, attempts: Option<i64>| {
            let waits: Waits = call.need(BACKOFF)?;
            let failed = number(&updated_at).unwrap_or_default();
            next_try(failed, &last_error.0, attempts.unwrap_or_default(), &waits)
        }
    ),
];

/// The kinds of errors when a message does not go out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    TooLong,
    BadFormat,
    /// The bot cannot reach the person.
    Forbidden,
    /// The chat, a part of it or the message is gone.
    NotFound,
    RateLimited,
    /// The connection failed before the app had the message.
    Transient,
    Unknown,
}

const NO_CHAT: &str = "chat not found";
/// The message or a part of the chat is gone, but the chat is there.
const NO_PART: [&str; 5] = [
    "message to edit not found",
    "message to reply not found",
    "thread not found",
    "topic_deleted",
    "message_id_invalid",
];

impl Kind {
    /// The kind of an error with these words, in small letters.
    pub(super) fn of(words: &str) -> Self {
        let has = |parts: &[&str]| parts.iter().any(|part| words.contains(part));
        if has(&["message_too_long", "too long"]) {
            Self::TooLong
        } else if has(&[
            "can't parse entities",
            "cant parse entities",
            "can't find end",
            "unsupported start tag",
        ]) || (has(&["entity"]) && has(&["parse"]))
            || (has(&["bad request"]) && has(&["entit"]))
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
        } else if has(&[NO_CHAT]) || has(&NO_PART) {
            Self::NotFound
        } else if has(&["flood", "too many requests", "retry after", "rate limit"]) {
            Self::RateLimited
        } else if never_arrived(words) {
            Self::Transient
        } else {
            Self::Unknown
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::TooLong => "too_long",
            Self::BadFormat => "bad_format",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::RateLimited => "rate_limited",
            Self::Transient => "transient",
            Self::Unknown => "unknown",
        }
    }
}

/// Whether the connection failed before the app could have the message. After another timeout, a second try can give
/// the message two times.
pub(super) fn never_arrived(words: &str) -> bool {
    [
        "connecterror",
        "connectionerror",
        "connectionreset",
        "connectionrefused",
        "connecttimeout",
        "network",
        "broken pipe",
        "remotedisconnected",
        "eoferror",
    ]
    .iter()
    .any(|part| words.contains(part))
}

/// Whether the whole chat is gone, and not only a part of it.
fn is_chat_missing(words: &str) -> bool {
    words.contains(NO_CHAT) && !NO_PART.iter().any(|part| words.contains(part))
}

/// The kind of an error after which nobody gets a message in this chat any more.
pub(super) fn is_chat_gone(error: &str) -> Option<Kind> {
    let words = error.to_lowercase();
    let kind = Kind::of(&words);
    (kind == Kind::Forbidden || kind == Kind::NotFound && is_chat_missing(&words)).then_some(kind)
}

/// The words of the text and of the error object that the function got as `exc`, in small letters.
async fn words(call: &Call, text: Option<String>) -> Result<String> {
    let mut words = vec![text.unwrap_or_default()];
    if call
        .get::<Value>("exc")
        .is_none_or(|error| !error.is_null())
    {
        let error = Live::argument(call, "exc");
        words.push(error.call("__str__", json!([])).await?);
        words.push(error.field("__class__.__name__").await?);
    }
    words.retain(|word| !word.is_empty());
    Ok(words.join(" ").to_lowercase())
}

/// The name of a chat in the list of the chats that are gone.
pub(super) fn target(platform: &str, chat: &str) -> String {
    format!("{}:{}", strip(platform).to_lowercase(), strip(chat))
}

/// How long to wait when an app says "too many messages" but no time.
const FLOOD_WAIT: f64 = 60.0;
const LONGEST_TIMER: f64 = 15.0 * 60.0;
/// The timer must end after the wait and not at the same moment.
const TIMER_SLACK: f64 = 2.0;
/// The error text of Hermes for "too many messages", with the seconds to wait after it.
const FLOOD: &str = "flood_control:";
/// How many times Hermes sends a message that did not go out.
pub(super) const MOST_TRIES: i64 = 3;

/// The waits before the second and the third try.
pub(super) type Waits = crate::gateway::rules::values::Tuple<Vec<f64>>;

/// `float(value)`, or `None` for a value that is no number.
pub(super) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => strip(text).parse().ok(),
        _ => None,
    }
}

/// The seconds in the own words of Telegram.
fn told_wait(error: &str) -> Option<f64> {
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?i-u:flood control exceeded)(?-s:.)*?(?i-u:retry in)\s+([0-9]+(?:\.[0-9]+)?)")
    });
    WORDS.captures(error)?[1].parse().ok()
}

pub(super) fn waits_for_connection(error: &str) -> bool {
    let error = strip(error).to_lowercase();
    ["send_path_degraded", "relay routing metadata unavailable"].contains(&&*error)
}

/// Whether the app refused the message because there were too many.
pub(super) fn is_flood(error: &str) -> bool {
    let error = strip(error).to_lowercase();
    error.starts_with(FLOOD) || told_wait(&error).is_some()
}

/// How long the app asked to wait.
pub(super) fn flood_wait(error: &str, default: f64) -> f64 {
    let error = strip(error).to_lowercase();
    let wait = match error.strip_prefix(FLOOD) {
        Some(seconds) => strip(seconds).parse().ok(),
        None => told_wait(&error),
    };
    wait.filter(|wait| *wait > 0.0).unwrap_or(default)
}

/// When a message that failed at this time can go out again. `None` means that only a restart sends it: the chat is
/// gone, or it is the last try.
pub(super) fn next_try(failed: f64, error: &str, tries: i64, waits: &Waits) -> Option<f64> {
    if is_flood(error) {
        return Some(failed + flood_wait(error, FLOOD_WAIT));
    }
    if waits_for_connection(error) {
        return Some(failed);
    }
    if is_chat_gone(strip(error)).is_some() || tries >= MOST_TRIES - 1 {
        return None;
    }
    let wait = waits.items.get(usize::try_from(tries).ok()?)?;
    Some(failed + wait)
}
