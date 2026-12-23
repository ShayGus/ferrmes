//! Whether a turn failed because the chat was too long for the model.

use serde_json::{Value, json};

use super::super::tools::or_nothing;
use crate::gateway::{
    access::ask::{Done, except},
    busy::values,
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const NAMES: &str = "gateway.run_turn_context_overflow";
/// A provider with one of these texts says that the chat is too long.
const TOO_LONG: [&str; 12] = [
    "context length",
    "context size",
    "context window",
    "maximum context",
    "token limit",
    "too many tokens",
    "reduce the length",
    "exceeds the limit",
    "request entity too large",
    "prompt is too long",
    "payload too large",
    "input is too long",
];
/// The question itself is too long, whatever the text says about the answer.
const INPUT_TOO_LONG: [&str; 2] = ["prompt is too long", "input is too long"];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_context_overflow:_overflow_verdict",
        |call, reason: String, err: String, history_len: i64| async {
            is_too_long(&Live::name(call, NAMES), &reason, &err, history_len).await
        }
    ),
    turn!(
        "gateway.run_turn_context_overflow:is_context_overflow_failure_result",
        |call, history_len: i64| async {
            let result = Live::argument(call, "agent_result");
            let names = ["failed", "compression_exhausted", "failure_reason", "error"];
            let [has_failed, is_full, reason, error]: [Value; 4] = values(&result, &names).await?;
            if !is_true(&has_failed) || is_true(&is_full) {
                return Ok(is_true(&has_failed));
            }
            let reason = or_nothing(&reason);
            let error = or_nothing(&error).to_lowercase();
            is_too_long(&result, strip(&reason), &error, history_len).await
        }
    ),
    turn!(
        "gateway.run_turn_context_overflow:_escaped_error_reason",
        |call, last_prompt_tokens: Value| async {
            let error = Live::argument(call, "error");
            let history = Live::argument(call, "history");
            let reason = reason_of(&error, &history, &last_prompt_tokens).await;
            Ok(except(reason)?.unwrap_or_else(|_| {
                tracing::warn!(
                    "Could not classify the escaped agent error; using the bare-400 guess"
                );
                String::new()
            }))
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_context_overflow:is_context_overflow_exception",
        |call| async {
            let error = Live::argument(call, "error");
            let count = Live::argument(call, "history").length().await?;
            let count = i64::try_from(count).unwrap_or(i64::MAX);
            let (text, reason) = match except(look_at(&error).await)? {
                Ok(None) => return Ok(false),
                Ok(Some(found)) => found,
                Err(_) => {
                    tracing::warn!(
                        "Could not classify the escaped agent error; using the bare-400 guess"
                    );
                    let text = error.function("builtins:str", [&error]).await;
                    (except(text)?.unwrap_or_default(), String::new())
                }
            };
            is_too_long(&error, &reason, &text.to_lowercase(), count).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_context_overflow:is_content_policy_exception",
        |call| async {
            let error = Live::argument(call, "error");
            let refused = "agent.error_classifier:FailoverReason.content_policy_blocked.value";
            let refused: String = error.other(refused).field("").await?;
            Ok(why(&error).await? == refused)
        }
    )
    .keeps(KEPT),
];

const KEPT: &[&str] = &["error", "history", "agent_result"];

async fn is_too_long(near: &Live<'_>, reason: &str, error: &str, count: i64) -> Done<bool> {
    if !reason.is_empty() {
        let is_size = near.other("agent.error_classifier:CONTEXT_PRESSURE_REASON_VALUES");
        if is_size.says("__contains__", [reason]).await? {
            return Ok(true);
        }
        // A shorter chat does not help against the other known reasons.
        if !["format_error", "unknown"].contains(&reason) {
            return Ok(false);
        }
    }
    let says_so = TOO_LONG.iter().any(|text| error.contains(text));
    Ok(says_so || (reason.is_empty() && error.contains("400") && count > 50))
}

/// The reason in the words of the agent, through Python by its name.
async fn why(error: &Live<'_>) -> Done<String> {
    let find = "gateway.run_turn_context_overflow:_escaped_error_reason";
    let args = ["error", "history", "last_prompt_tokens"].map(Object::argument);
    error.function(find, args).await
}

/// The text of the error and its reason, or `None` when only the answer was too long.
async fn look_at(error: &Live<'_>) -> Done<Option<(String, String)>> {
    let text = if error.is_true().await? {
        error.function("builtins:str", [error]).await?
    } else {
        String::new()
    };
    let is_answer = error.other("gateway.run_turn_context_overflow:is_output_cap_error");
    let rest = "gateway.run_turn_context_overflow:parse_available_output_tokens_from_error";
    let is_answer = is_answer.says("", [&text]).await?
        || !error.function::<Value>(rest, [&text]).await?.is_null();
    let lower = text.to_lowercase();
    if is_answer && !INPUT_TOO_LONG.iter().any(|text| lower.contains(text)) {
        return Ok(None);
    }
    Ok(Some((text, why(error).await?)))
}

async fn reason_of(error: &Live<'_>, history: &Live<'_>, known: &Value) -> Done<String> {
    let known = known.as_i64().filter(|known| *known > 0);
    let tokens = if let Some(known) = known {
        known
    } else {
        let guess = "gateway.run_turn_context_overflow:estimate_messages_tokens_rough";
        error.function(guess, [history]).await?
    };
    let sort = error.other("gateway.run_turn_context_overflow:classify_api_error");
    let named = json!({"approx_tokens": tokens, "num_messages": history.length().await?});
    let found = sort.part_of_named("", [error], named).await?;
    found.field("reason.value").await
}
