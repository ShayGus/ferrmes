//! The result of a turn that has no answer, or only a part of one: what the person sees, and what the chat keeps.

use serde_json::{Value, json};

use super::{
    super::tools::{is_dict, or_nothing, some},
    errors::is_provider_error,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::Done,
    busy::values,
    delivery::objects::translated,
    python::{first_letters, strip, whole_number, words},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, is_true},
    },
};

const STOPS: [&str; 7] = [
    "stop requested",
    "session reset requested",
    "execution timed out (inactivity)",
    "sse client disconnected",
    "session ended while the turn was running",
    "gateway shutting down",
    "gateway restarting",
];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run:_is_control_interrupt_message",
        &[],
        |_call, message: Value| {
            let text = or_nothing(&message);
            let text = words(&text).collect::<Vec<_>>().join(" ").to_lowercase();
            STOPS.contains(&text.as_str())
        }
    ),
    flow!(
        "gateway.run:_normalize_empty_agent_response",
        |call, response: Value, history_len: Value| async {
            let turn = Live::argument(call, "agent_result");
            answer(&turn, response, history_len).await
        }
    )
    .keeps(&["agent_result"]),
    flow!(
        "gateway.run:_is_gateway_hidden_reasoning_incomplete_turn",
        |call| async {
            let turn = Live::argument(call, "agent_result");
            Ok(is_dict(&turn).await? && Turn::of(&turn).await?.only_thought())
        }
    )
    .keeps(&["agent_result"]),
    flow!(
        "gateway.run:_should_clear_resume_pending_after_turn",
        |call| async {
            // The mark says that the turn goes on after a restart. A turn that somebody stopped keeps it.
            let turn = Live::argument(call, "agent_result");
            if !is_dict(&turn).await? {
                return Ok(false);
            }
            let keys = ["interrupted", "failed", "partial", "error", "completed"];
            let [bad @ .., is_complete]: [Value; 5] = values(&turn, &keys).await?;
            Ok(!bad.iter().any(is_true) && is_complete != false)
        }
    )
    .keeps(&["agent_result"]),
    flow!(
        "gateway.run:_preserve_queued_followup_history_offset",
        |call| async {
            let next = Object::argument("followup_result");
            let mut places = [None, None];
            for (name, place) in ["current_result", "followup_result"]
                .into_iter()
                .zip(&mut places)
            {
                let turn = Live::argument(call, name);
                if !is_dict(&turn).await? {
                    return Ok(json!(next));
                }
                let [value]: [Value; 1] = values(&turn, &["history_offset"]).await?;
                let is_whole = value.is_i64() || value.is_boolean();
                *place = whole_number(&value).filter(|_| is_whole);
            }
            // The rows of the first turn are new too, so its place counts.
            Ok(match places {
                [Some(first), next] if next.is_none_or(|next| next > first) => json!({
                    (NEW.as_str()): "builtins:dict",
                    "args": [Object::argument("followup_result")],
                    "named": {"history_offset": first},
                }),
                _ => json!(next),
            })
        }
    )
    .keeps(&["current_result", "followup_result"]),
];

/// What the agent says about its turn.
struct Turn {
    failed: Value,
    error: Value,
    reason: Value,
    calls: i64,
    interrupted: Value,
    partial: Value,
    text: Value,
}

impl Turn {
    async fn of(turn: &Live<'_>) -> Done<Self> {
        let keys = [
            "failed",
            "error",
            "failure_reason",
            "api_calls",
            "interrupted",
            "partial",
            "final_response",
        ];
        let [failed, error, reason, calls, interrupted, partial, text] =
            values(turn, &keys).await?;
        let calls: Value = calls;
        Ok(Self {
            failed,
            error,
            reason,
            calls: some(&calls).and_then(whole_number).unwrap_or_default(),
            interrupted,
            partial,
            text,
        })
    }

    /// Whether the model thought until the last try and never wrote an answer. Its text is then only the error.
    fn only_thought(&self) -> bool {
        if is_true(&self.failed) || is_true(&self.interrupted) || !is_true(&self.partial) {
            return false;
        }
        let [error, text] = [&self.error, &self.text].map(or_nothing);
        let (error, text) = (strip(&error), strip(&text));
        error.to_lowercase().contains("remained incomplete after")
            && (text.is_empty() || text == error)
    }
}

/// The text that the person sees. A turn without a text gets one, so that no message ends in silence.
async fn answer(turn: &Live<'_>, response: Value, known_rows: Value) -> Done<Value> {
    let check = "gateway.run:is_context_overflow_failure_result";
    let is_too_long: bool = turn.function(check, (turn, known_rows)).await?;
    if is_true(&response) && !(is_too_long && is_provider_error(&or_nothing(&response))) {
        return Ok(response);
    }
    let state = Turn::of(turn).await?;
    let say = async |key: &str| {
        let key = format!("gateway.errors.{key}");
        Ok(translated(turn, &key, json!({})).await?.into())
    };
    if is_true(&state.failed) {
        let detail = match some(&state.error) {
            Some(error) => or_nothing(error),
            None => translated(turn, "gateway.shared.unknown_error", json!({})).await?,
        };
        let text = detail.to_lowercase();
        let reason = or_nothing(&state.reason);
        if reason.starts_with("session_persistence_failed") || text.contains("session storage") {
            // A new chat would lose the old one, and the disk would still be full.
            let explain = "gateway.run:storage_failure_reply";
            return turn.function(explain, (turn, reason, text)).await;
        }
        if is_too_long {
            return turn
                .function("gateway.run:_context_overflow_reply", ())
                .await;
        }
        tracing::warn!(
            "Agent turn failed; reply sanitized for chat. Detail: {}",
            first_letters(&detail, 500)
        );
        return say("generic_failed").await;
    }
    if is_true(&state.interrupted) {
        // A turn that did work was stopped on purpose. Without any work an old stop ended it before its start.
        return if state.calls == 0 {
            say("interrupted_before_start").await
        } else {
            Ok(response)
        };
    }
    if state.calls > 0 {
        let is_hidden = "gateway.run:_is_gateway_hidden_reasoning_incomplete_turn";
        if turn.function(is_hidden, [turn]).await? {
            return Ok("".into());
        }
        return if is_true(&state.partial) {
            partial(turn, &state).await.map(Value::from)
        } else {
            say("no_response").await
        };
    }
    if state.calls == 0 && !is_true(&state.partial) {
        return say("previous_turn_cleanup").await;
    }
    Ok(response)
}

/// The words about a turn that ended in the middle.
async fn partial(turn: &Live<'_>, state: &Turn) -> Done<String> {
    let error = match some(&state.error) {
        Some(error) => or_nothing(error),
        None => translated(turn, "gateway.errors.processing_incomplete", json!({})).await?,
    };
    let is_raw = is_provider_error(&error);
    let codes = turn.other("agent.turn_failure_copy:SITE_FAILURE_CODES");
    let is_known = codes.says("__contains__", [or_nothing(&state.reason)]);
    if is_known.await? && !strip(&error).is_empty() && !is_raw {
        // This text already says what the person can do.
        return Ok(if error.starts_with("⚠️") {
            error
        } else {
            format!("⚠️ {error}")
        });
    }
    let reason = if is_raw {
        tracing::warn!(
            "Agent turn ended partially; reply sanitized for chat. Detail: {}",
            first_letters(&error, 500)
        );
        String::new()
    } else {
        format!(": {}", first_letters(&error, 200))
    };
    let key = "gateway.errors.stopped_before_finishing";
    translated(turn, key, json!({"reason": reason})).await
}
