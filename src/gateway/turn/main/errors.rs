//! What a person reads when the model or its provider has a problem. The raw error stays in the log.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::Done,
    delivery::objects::translated,
    pattern::Pattern,
    python::{first_letters, is_space, number, str_of, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::is_true,
    },
};

/// The longest text and the most line breaks that an error of a provider has.
const MAX_LETTERS: usize = 400;
const MAX_BREAKS: usize = 4;
/// A limit that ends earlier is a short pause.
const SHORT_PAUSE: f64 = 120.0;
const SENTINEL: &str = "<|eos|>";
const STOPPED: &str = "agent.conversation_loop:INTERRUPT_WAITING_FOR_MODEL_PREFIX";
const OF_PLATFORM: &str = ".platform.value";
/// Programs read the texts of these places, so they get them as they are.
const RAW: [&str; 4] = ["local", "api_server", "webhook", "msgraph_webhook"];

static RATE_LIMIT: Pattern = Pattern::new(
    r"(rate\s+limit|rate-limited|\b429\b|quota|usage\s+limit)",
    "i",
);
static LOGIN: Pattern = Pattern::new(
    r"(provider\s+authentication\s+failed|incorrect\s+api\s+key|invalid\s+api\s+key|(?<![\d:,.])401(?!\d))",
    "i",
);
static POLICY: Pattern = Pattern::new(
    concat!(
        r"(cybersecurity\s+risk|security\s+policy|safety\s+policy|policy\s+violation|violat(?:e|es|ed|ion)",
        r"|blocked\s+(?:because|by|under)|request\s+(?:was\s+)?(?:blocked|rejected)|disallowed|moderation)"
    ),
    "i",
);
/// The connection was there, and it broke. This says nothing about the program at the other end.
static INTERRUPTED: Pattern = Pattern::new(
    concat!(
        r"(connection\s+reset|connection\s+aborted|errno\s+104\b|errno\s+103\b|broken\s+pipe|server\s+disconnected",
        r"|peer\s+closed\s+connection|connection\s+was\s+closed|network\s+connection\s+lost|unexpected\s+eof",
        r"|incomplete\s+chunked\s+read|response\s+ended\s+prematurely|socket\s+hang\s+up",
        r"|(?:\w+\.)?remoteprotocolerror|(?:\w+\.)?readerror)"
    ),
    "i",
);
/// Nothing took the connection.
static UNREACHABLE: Pattern = Pattern::new(
    concat!(
        r"(connection\s+refused|actively\s+refused|winerror\s+10061\b|errno\s+111\b|no\s+route\s+to\s+host",
        r"|network\s+is\s+unreachable|cannot\s+connect|failed\s+to\s+establish|could\s+not\s+connect",
        r"|(?:\w+\.)?connect\s*(?:error|timeout))"
    ),
    "i",
);
static NO_CONNECTION: Pattern = Pattern::new(
    concat!(
        r"((?:\w+\.)?(?:api\s*)?connection\s*(?:error|timeout)|(?:\w+\.)?connect\s*(?:error|timeout)",
        r"|connection\s+refused|connection\s+reset|connection\s+aborted|actively\s+refused|winerror\s+10061\b",
        r"|errno\s+111\b|no\s+route\s+to\s+host|network\s+is\s+unreachable|cannot\s+connect",
        r"|failed\s+to\s+establish|could\s+not\s+connect)"
    ),
    "i",
);
/// The words at the start of an error. An answer of the model does not begin with them.
static ENVELOPE: Pattern = Pattern::new(
    concat!(
        r"^\s*(\W*\s*)?(api\s+(?:call\s+)?failed|provider\s+authentication\s+failed|non-retryable\s+error",
        r"|rate\s+limited\s+after\s+\d+\s+(?:retries|attempts?)\b|error\s+code\s*:|http\s*\d{3}\b",
        r"|incorrect\s+api\s+key|invalid\s+api\s+key",
        r"|unexpected\s+status\s+\d{3}\s+(?:[A-Za-z][\w' -]{0,40}|<unknown status code>):",
        r"|(?:\w+\.)?(?:api\s*)?connection\s*(?:error|timeout)|(?:\w+\.)?connect\s*(?:error|timeout)",
        r"|connection\s+refused|connection\s+reset|connection\s+aborted|actively\s+refused|winerror\s+10061\b",
        r"|errno\s+111\b|all\s+connection\s+attempts\s+failed)"
    ),
    "i",
);

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run:_gateway_platform_value",
        &[OF_PLATFORM],
        |call| platform(call)?
    ),
    plain!(
        "gateway.run:_gateway_surface_passes_raw_text",
        &[OF_PLATFORM],
        |call| is_raw(&platform(call)?)
    ),
    flow!(
        "gateway.run:_redact_gateway_user_facing_secrets",
        |call, text: String| async { without_secrets(&Live::argument(call, "text"), &text).await }
    ),
    flow!(
        "gateway.run:_redact_approval_command",
        |call, cmd: Value| async {
            let hide = Live::name(call, "agent.redact:redact_approval_display");
            hide.call_named::<Value>("", [cmd], json!({"force": true}))
                .await
        }
    ),
    flow!("gateway.run:_context_overflow_reply", |call| async {
        let near = Live::name(call, "agent.i18n:t");
        translated(&near, "gateway.errors.context_overflow", json!({})).await
    }),
    flow!(
        "gateway.run:_rate_limit_reply",
        |call, text: String| async { of_limit(&Live::argument(call, "text"), &text).await }
    ),
    flow!(
        "gateway.run:_gateway_provider_error_reply",
        |call, text: String| async { reply(&Live::argument(call, "text"), &text).await }
    ),
    plain!(
        "gateway.run:_looks_like_gateway_provider_error",
        &[],
        |_call, text: Value| is_true(&text) && is_provider_error(&str_of(&text))
    ),
    flow!(
        "gateway.run:_sanitize_gateway_final_response",
        &[OF_PLATFORM, STOPPED],
        |call, text: Value| async {
            let is_raw = platform(call).is_some_and(|platform| is_raw(&platform));
            if is_raw || !is_true(&text) {
                return Ok(text);
            }
            // Half of a letter breaks the apps. The text has U+FFFD for it since it came to Rust.
            let mut text = str_of(&text);
            text.truncate(end_of_text(&text));
            let stopped: Option<String> = call.need(STOPPED);
            if stopped.is_some_and(|stopped| strip(&text).starts_with(&stopped)) {
                return Ok("".into());
            }
            let near = Live::argument(call, "text");
            let text = without_secrets(&near, &text).await?;
            if is_provider_error(&text) {
                return reply(&near, &text).await.map(Value::from);
            }
            Ok(text.into())
        }
    ),
];

/// `str(getattr(platform, "value", platform) or "").strip().lower()`.
pub(super) fn platform(call: &Call) -> Option<String> {
    let value = match call.maybe::<Value>(OF_PLATFORM).ok()? {
        Some(value) => value,
        None => call.get("platform")?,
    };
    let name = Some(&value).filter(|value| is_true(value));
    Some(strip(&name.map_or_default(str_of)).to_lowercase())
}

pub(super) fn is_raw(platform: &str) -> bool {
    RAW.contains(&platform)
}

/// No key and no password goes to an app, also when the settings turn this off.
pub(super) async fn without_secrets(near: &Live<'_>, text: &str) -> Done<String> {
    let hide = "agent.redact_phone_policy:redact_for_chat_egress";
    near.function(hide, [text]).await
}

/// Whether a text is the error of a provider and no answer. An error is short and begins with one of the known words.
pub(super) fn is_provider_error(text: &str) -> bool {
    let text = strip(text);
    first_letters(text, MAX_LETTERS).len() == text.len()
        && text.matches('\n').count() <= MAX_BREAKS
        && ENVELOPE.is_in(text)
}

/// Where the text ends without the control signs that some providers put behind an answer.
fn end_of_text(text: &str) -> usize {
    let whole = text.trim_end_matches(is_space);
    let kept = whole.trim_end_matches(SENTINEL);
    if kept.len() == whole.len() {
        return text.len();
    }
    kept.trim_end_matches(is_space).len()
}

/// The text for a limit of the provider. A long one names the time when it ends.
async fn of_limit(near: &Live<'_>, text: &str) -> Done<String> {
    let find = "agent.retry_utils:reset_delay_from_message";
    let seconds: Value = near.function(find, [text]).await?;
    if number(&seconds).is_none_or(|seconds| seconds < SHORT_PAUSE) {
        return translated(near, "gateway.errors.rate_limited", json!({})).await;
    }
    let window = "agent.retry_utils:format_reset_window";
    let window: Value = near.function(window, [seconds]).await?;
    let named = json!({"window": window});
    translated(near, "gateway.errors.usage_limit_resets", named).await
}

/// The first kind that fits counts. A limit comes first, because its error often has words about the login too.
async fn reply(near: &Live<'_>, text: &str) -> Done<String> {
    if RATE_LIMIT.is_in(text) {
        return of_limit(near, text).await;
    }
    let kinds = [
        (&LOGIN, "auth_failed"),
        (&POLICY, "bad_request"),
        (&INTERRUPTED, "connection_interrupted"),
        (&UNREACHABLE, "unreachable"),
        (&NO_CONNECTION, "connection_unknown"),
    ];
    let kind = kinds.iter().find(|(pattern, _)| pattern.is_in(text));
    let kind = kind.map_or("provider_kept_failing", |(_, kind)| kind);
    translated(near, &format!("gateway.errors.{kind}"), json!({})).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_short_text_that_begins_with_an_error_is_one() {
        assert!(is_provider_error("  ⚠️ HTTP 401: Unauthorized"));
        assert!(is_provider_error("API call failed after 3 retries"));
        assert!(!is_provider_error("The page answers with HTTP 401."));
        assert!(!is_provider_error(&format!("HTTP 500 {}", "x".repeat(400))));
        assert!(!is_provider_error("HTTP 500\n\n\n\n\nx"));
    }

    #[test]
    fn the_control_signs_at_the_end_go_away() {
        for (text, kept) in [
            ("done <|eos|><|eos|>\n", "done"),
            ("<|eos|> is a sign ", "<|eos|> is a sign "),
            ("<|eos|>", ""),
        ] {
            assert_eq!(&text[..end_of_text(text)], kept);
        }
    }
}
