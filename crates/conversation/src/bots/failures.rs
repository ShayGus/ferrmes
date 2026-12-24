//! Why the turn of a bot failed, as one word of a closed list: `bots.failure_reasons`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::{
    python::{is_true, pattern, str_of, strip},
    rules::{Answer, Rule, macros::plain},
    skins::texts,
};

pub const RULES: &[Rule] = &[
    plain!(
        "bots.failure_reasons:retry_action",
        &[],
        |call, reason: String| again(&reason)
    ),
    plain!(
        "bots.failure_reasons:turn_failure_text",
        &[],
        |call, stdout: Option<String>, stderr: Option<String>| both(
            stdout.as_deref(),
            stderr.as_deref()
        )
    ),
    Rule::plain("bots.failure_reasons:result_retry_action", &[], |call| {
        let result: Value = call.get("result")?;
        let result = texts(&result).filter(|result| result.get("failed").is_some_and(is_true));
        let Some(result) = result else {
            return Answer::of(&"none");
        };
        // Another type of value is an error in Python.
        let text = |name: &str| match result.get(name) {
            Some(value) if is_true(value) => value.as_str().map(Some),
            _ => Some(None),
        };
        let text = both(text("error")?, text("failure_reason")?);
        Answer::of(&again(reason_of(&text)))
    }),
    plain!(
        "bots.failure_reasons:classify_agent_error",
        &[],
        |call, text: Value| {
            let text = Some(text).filter(is_true);
            reason_of(&text.as_ref().map(str_of).unwrap_or_default())
        }
    ),
];

/// What to do after a failure. A turn starts again only when that can help, and always in the same conversation.
fn again(reason: &str) -> &'static str {
    match reason {
        "runtime_offline"
        | "delivery_timeout"
        | "provider_rate_limit"
        | "provider_server_error" => "resume",
        "context_overflow" => "compress_then_resume",
        _ => "none",
    }
}

/// Both texts of a program that failed.
fn both(first: Option<&str>, second: Option<&str>) -> String {
    let texts = [first, second].into_iter().flatten().map(strip);
    let texts: Vec<_> = texts.filter(|text| !text.is_empty()).collect();
    texts.join("\n")
}

macro_rules! with_number {
    ($number:literal, $rest:literal) => {
        concat!(
            r"(?i)(?:error code:?\s*|status(?:\s*code)?:?\s*|http\s*)",
            $number,
            r"\b",
            $rest
        )
    };
}

/// The first one that is in the text counts.
static REASONS: LazyLock<[(Regex, &str); 8]> = LazyLock::new(|| {
    [
        // This text also names a key, so it comes before the rules for keys.
        (
            r"(?i)could not read this profile's [^(]+\(an internal profile-scoping bug|served_profile_child_env\(inherit_credentials=true\)",
            "target_scope_unresolved",
        ),
        (
            with_number!("(?:401|403)", "|authentication_error|invalid api key"),
            "provider_auth_or_access",
        ),
        (
            with_number!("402", "|out of funds|quota|balance"),
            "provider_quota_limit",
        ),
        (with_number!("429", "|rate.?limit"), "provider_rate_limit"),
        (
            with_number!(r"5\d{2}", "|server[ _]?error|overloaded"),
            "provider_server_error",
        ),
        (
            r"(?i)context length|context_overflow|maximum context",
            "context_overflow",
        ),
        (
            r"(?i)no llm provider configured|missing config|no access token",
            "missing_config",
        ),
        (
            r"(?i)model .*(not found|does not exist)|model_not_found",
            "model_unavailable",
        ),
    ]
    .map(|(text, reason)| (pattern(text), reason))
});

/// The word for the text of an error.
pub fn reason_of(text: &str) -> &'static str {
    let known = REASONS.iter().find(|(pattern, _)| pattern.is_match(text));
    known.map_or("unknown", |(_, reason)| reason)
}
