//! The most requests of a turn, and its end when they are used up (`resolve_turn_limit` of `hermes_cli/config.py`,
//! `handle_max_iterations` of `agent/chat_completion_helpers.py`).

use std::{fmt::Display, sync::LazyLock};

use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use regex::Regex;
use tracing::{debug, warn};

use crate::json_fmt::{compile_regex, strip};

/// The limit of a turn without a limit (`sys.maxsize`).
pub const NO_TURN_LIMIT: i64 = i64::MAX;

/// The last message of a turn that used all its requests. It asks for one more answer, and the chat keeps it. If the
/// person stops that request, the message leaves the chat.
pub const SUMMARY_REQUEST: &str = "You've reached the maximum number of tool-calling iterations allowed. Please provide \
    a final response summarizing what you've found and accomplished so far, without calling any more tools.";

const NO_LIMIT: [&str; 9] = [
    "none",
    "null",
    "unlimited",
    "infinite",
    "infinity",
    "inf",
    "∞",
    "-1",
    "0",
];

static THOUGHTS: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?s)<think>.*?</think>[\s\x1c-\x1f]*"));

/// The most requests of one turn, from `agent.max_turns` or the text of `HERMES_MAX_ITERATIONS`. At least 1.
#[must_use]
pub fn resolve_turn_limit(setting: Option<&Yaml>) -> i64 {
    let limit = match setting {
        None | Some(Yaml::Null | Yaml::Bool(_)) => None,
        Some(Yaml::Text(text)) => limit_in(text),
        Some(number @ (Yaml::Integer(_) | Yaml::Float(_))) => number.to_integer(),
        Some(other) => {
            let kind = match other {
                Yaml::List(_) => "list",
                Yaml::Map(_) => "dict",
                Yaml::Date(_) => "date",
                _ => "datetime",
            };
            debug!(target: "hermes_cli.config", "resolve_turn_limit: unsupported type {kind} ({other}) → default {NO_TURN_LIMIT}");
            None
        }
    };
    limit.filter(|limit| *limit > 0).unwrap_or(NO_TURN_LIMIT)
}

fn limit_in(text: &str) -> Option<i64> {
    let word = strip(text).to_lowercase();
    if word.is_empty() || NO_LIMIT.contains(&word.as_str()) {
        return None;
    }
    let word = Yaml::Text(word);
    let limit = word
        .to_integer()
        .or_else(|| Yaml::Float(word.to_float()?).to_integer());
    if limit.is_none() {
        debug!(target: "hermes_cli.config", "resolve_turn_limit: unparseable value {} → default {NO_TURN_LIMIT}", str_repr(text));
    }
    limit
}

/// The exit reason of a turn that used all its requests.
#[must_use]
pub fn limit_exit_reason(api_calls: i64, limit: i64) -> String {
    format!("max_iterations_reached({api_calls}/{limit})")
}

/// What the person reads before the [last request](SUMMARY_REQUEST): a line for each surface, and one for a terminal.
#[must_use]
pub fn limit_notices(api_calls: i64, limit: i64) -> [String; 2] {
    [
        format!("⚠️ Iteration budget exhausted ({api_calls}/{limit}) — asking model to summarise"),
        format!("⚠️  Reached maximum iterations ({limit}). Requesting summary..."),
    ]
}

/// The end of the turn from the answer to the last request: its text as the model wrote it, and whether it has tool
/// calls, which do not run. `None`: the same request goes out once more. The end is the answer and the last row.
#[must_use]
pub fn limit_summary(text: &str, has_tool_calls: bool, is_retry: bool) -> Option<String> {
    if has_tool_calls {
        warn!(target: "agent.chat_completion_helpers", "Iteration summary emitted tool calls; discarding them");
    }
    let text = strip(text);
    if text.is_empty() && !is_retry {
        return None;
    }
    let summary = THOUGHTS.replace_all(text, "");
    let summary = match strip(&summary) {
        "" => "I reached the iteration limit and couldn't generate a summary.",
        summary => summary,
    };
    Some(summary.to_owned())
}

/// The end of the turn if the last request failed.
#[must_use]
pub fn without_limit_summary(limit: i64, error: &impl Display) -> String {
    warn!(target: "agent.chat_completion_helpers", "Failed to get summary response: {error}");
    format!(
        "I ran out of steps for this turn ({limit} tool calls) before finishing, and couldn't produce a summary. Send \
         `continue` to keep going, or raise `max_iterations` in your config."
    )
}
