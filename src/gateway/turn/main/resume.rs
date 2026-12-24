//! A turn that a restart stopped: how old it can be, and the note that tells the agent to go on.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::{Done, except, is_a, must, variable},
    busy::made,
    python::{number, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Truth, Tuple, is_true},
    },
};

/// How long after a restart the gateway goes on with a turn on its own.
const FRESH_SECONDS: f64 = 3600.0;
/// How long new messages wait at a start, for the stopped turns and for the tools.
const DRAIN_SECONDS: f64 = 30.0;
const WARM_UP_SECONDS: f64 = 20.0;
/// A larger number is a time in milliseconds.
const MOST_SECONDS: f64 = 10_000_000_000.0;
const NOTE: &str = "gateway.run:build_resume_recovery_note";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_coerce_gateway_timestamp",
        |call, value: Value| async { seconds_of(&Live::argument(call, "value"), &value).await }
    ),
    flow!(
        "gateway.run:_auto_continue_freshness_window",
        |call| async {
            let window = "gateway.session_lifecycle:auto_continue_freshness_window";
            Live::name(call, window).call::<Value>("", ()).await
        }
    ),
    flow!(
        "gateway.run:_startup_restore_drain_timeout_secs",
        |call| async {
            let near = Live::name(call, "os:getenv");
            seconds_from(&near, "HERMES_STARTUP_RESTORE_DRAIN_TIMEOUT", DRAIN_SECONDS).await
        }
    ),
    flow!("gateway.run:_startup_warmup_timeout_secs", |call| async {
        let near = Live::name(call, "os:getenv");
        seconds_from(&near, "HERMES_STARTUP_WARMUP_TIMEOUT", WARM_UP_SECONDS).await
    }),
    flow!(
        "gateway.run:_float_env",
        |call, name: String, default: f64| async {
            seconds_from(&Live::name(call, "os:getenv"), &name, default).await
        }
    ),
    flow!(
        "gateway.run:_is_fresh_gateway_interruption",
        |call, value: Value, now: Option<f64>, window_secs: Option<f64>| async {
            let near = Live::argument(call, "value");
            let window = window_secs.unwrap_or(FRESH_SECONDS);
            if window <= 0.0 {
                return Ok(true);
            }
            let Some(at) = seconds_of(&near, &value).await? else {
                return Ok(true);
            };
            let now = match now {
                Some(now) => now,
                None => near.function("time:time", ()).await?,
            };
            Ok(now - at <= window)
        }
    ),
    flow!(NOTE, |call,
                 reason: Value,
                 message: Value,
                 interactive: Truth| async {
        let (history, shown) = (Object::argument("history"), Object::argument("shown"));
        let calls = "gateway.run:unanswered_tool_calls_record";
        let calls: String = Live::name(call, calls).call("", (history, shown)).await?;
        let message = Some(message)
            .filter(is_true)
            .map(|message| str_of(&message));
        Ok(note(&reason, message.as_deref(), interactive.0, &calls))
    })
    .keeps(&["history", "shown"]),
    flow!(
        "gateway.run:_prepare_resume_pending_message",
        |call, reason: Value, message: Value, interactive: Truth| async {
            let text = Some(&message).filter(|message| is_true(message));
            let named = json!({
                "interactive": interactive.0,
                "history": Object::argument("history"),
                "shown": Object::argument("shown"),
            });
            let args = (reason, text.cloned().unwrap_or_else(|| "".into()));
            let note: String = Live::name(call, NOTE).call_named("", args, named).await?;
            // The chat keeps the words of the person. An empty text would break the next question to the model.
            let kept = message.as_str().filter(|text| !strip(text).is_empty());
            let kept = kept.map_or_else(|| note.clone(), str::to_owned);
            Ok(Tuple {
                items: (note, kept),
            })
        }
    )
    .keeps(&["history", "shown"]),
    flow!("gateway.run:_warm_turn_machinery_sync", |call| async {
        warm_up(&Live::name(call, "importlib:import_module")).await
    }),
    plain!("gateway.run:_as_thread_info", &[], |_call, info: Value| {
        let pair = serde_json::from_value::<Tuple<(String, String)>>(info);
        pair.ok()
    }),
];

/// The seconds since 1970 of a time that some app or the database gave. Some apps count in milliseconds.
async fn seconds_of(near: &Live<'_>, value: &Value) -> Done<Option<f64>> {
    let seconds = |number: f64| {
        Some(if number > MOST_SECONDS {
            number / 1000.0
        } else {
            number
        })
    };
    let text = match value {
        Value::String(text) => strip(text),
        Value::Null | Value::Bool(_) => return Ok(None),
        Value::Object(value) if !value.contains_key("$float") => {
            let class = Object::name("datetime:datetime");
            let is_time = near.function("builtins:isinstance", (value, class)).await?;
            return if is_time {
                near.call("timestamp", ()).await.map(Some)
            } else {
                Ok(None)
            };
        }
        value => return Ok(number(value).and_then(seconds)),
    };
    if text.is_empty() {
        return Ok(None);
    }
    if let Some(number) = number(&text.into()) {
        return Ok(seconds(number));
    }
    let time = async {
        let time = near.made_by("datetime:datetime.fromisoformat", [text]);
        must(time.await?)?.call("timestamp", ()).await
    };
    match time.await {
        Ok(time) => Ok(Some(time)),
        Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// A number of a variable of the environment.
async fn seconds_from(near: &Live<'_>, name: &str, default: f64) -> Done<f64> {
    let value = variable(near, name).await?;
    let value = value.filter(|value| !value.is_empty());
    let value = value.and_then(|value| number(&value.into()));
    Ok(value.unwrap_or(default))
}

/// The note for the agent. Without a `message` nobody wrote, and the agent goes on alone. It must not do a step again
/// whose result is not known.
fn note(reason: &Value, message: Option<&str>, has_person: bool, calls: &str) -> String {
    let reason = match reason.as_str() {
        Some("restart_timeout") => "a gateway restart",
        Some("shutdown_timeout") => "a gateway shutdown",
        _ => "a gateway interruption",
    };
    let what = match (message, has_person) {
        (Some(_), _) => {
            "The user's NEW message below comes first. If it asks to continue, or steers or corrects the \
             interrupted task, carry on with that task from the preserved conversation history. If it cancels \
             the task or asks about something else, follow the new message instead and do not resume the \
             old task unasked."
        }
        (None, true) => {
            "Review the conversation history and CONTINUE the interrupted task, answering the latest unanswered \
             user request to completion. You may briefly mention that the session was restored, but do not stop \
             at a restore-only acknowledgement or ask a generic question about what to do next."
        }
        (None, false) => {
            "No user is present on this non-interactive platform, so do NOT emit a 'session restored' \
             acknowledgement or ask questions. Review the conversation history and CONTINUE the interrupted \
             task to completion."
        }
    };
    let unsure = if has_person {
        "stop and ask the user one specific question about that step."
    } else {
        "do not retry it; report that step as unverified."
    };
    let message = message.map_or_default(|message| format!("\n\n{message}"));
    format!(
        "[System note: The previous turn was interrupted by {reason}; the gateway is now back online. \
         Any restart/shutdown command in the history has already run — do NOT re-execute or verify it. \
         {what} Do NOT re-run tool calls whose results already appear in the history — resume from the first step \
         that has no recorded result. A tool call with no recorded result has an UNKNOWN effect: inspect current \
         state before retrying it. If the effect cannot be verified and retrying could duplicate an external or \
         irreversible action, {unsure}{calls}]{message}"
    )
}

/// Loads what the first turn needs, so the first person does not wait for it. The answer is the number of tools.
async fn warm_up(near: &Live<'_>) -> Done<usize> {
    let settings = "hermes_cli.config:load_config_readonly";
    near.call::<Value>("", ["run_agent"]).await?;
    let config = made(settings, &json!([]));
    let tools = "tools.toolsets:_get_platform_tools";
    let tools = near.function::<Value>("builtins:sorted", [made(tools, &(config, "cli"))]);
    let tools = except(tools.await)?.unwrap_or_else(|_| {
        tracing::debug!("platform toolset resolution failed; warming the full tool surface");
        Value::Null
    });
    let read = near.other("tools.schemas:get_tool_definitions");
    let named = json!({"enabled_toolsets": tools, "quiet_mode": true});
    let tools = read.part_of_named("", (), named).await?;
    let agent: Value = near
        .other(settings)
        .part_of("", ())
        .await?
        .call("get", ["agent"])
        .await?;
    let probe = crate::gateway::access::dictionary::field(&agent, "environment_probe");
    if probe.is_none_or(is_true) {
        let probe = "agent.environment_probe:get_environment_probe_line";
        near.function::<Value>(probe, ()).await?;
    }
    let context = near.other("gateway.run:_resolve_gateway_model_context");
    let work = async {
        let context = context.part_of("", ()).await?;
        let fields_of = ["model", "context_length", "context_source"];
        crate::gateway::busy::fields::<(Value, Value, Value)>(&context, &fields_of).await
    };
    if let Ok((model, length, source)) = except(work.await)? {
        let [model, length, source] = [model, length, source].map(|value| str_of(&value));
        tracing::info!("Model context warmed: {model} -> {length} tokens ({source})");
    } else {
        tracing::debug!("model-context warm-up failed (non-fatal)");
    }
    tools.length().await
}
