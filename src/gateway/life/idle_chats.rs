//! Which chats are quiet for long enough, so that the gateway can make their history shorter. It is
//! `gateway/run_watchers_idle.py` of Hermes.

use serde_json::{Value, json};

use super::objects::{adapters, known_state, method, pairs, state, things, values};
use crate::gateway::{
    commands::step::Step,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Set,
    },
};

const SECONDS: &str = ".agent.compression_idle_compact_after_seconds";
const ENABLED: &str = ".agent.compression_enabled";
const NOW: &str = "gateway.run_watchers_idle:time.time";
const STRETCHES: &str = "_idle_compaction_stretches";
const BUFFERS: [&str; 2] = ["_pending_messages", "_active_sessions"];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_watchers_idle:idle_policy_seconds",
        &[SECONDS, ENABLED],
        |call| {
            let is_enabled: Option<Value> = call.maybe(ENABLED).ok()?;
            let seconds: Option<Value> = call.maybe(SECONDS).ok()?;
            let seconds = seconds.as_ref().and_then(Value::as_i64);
            match is_enabled {
                Some(Value::Bool(true)) => seconds.unwrap_or_default().max(0),
                _ => 0,
            }
        }
    ),
    flow!("gateway.run_watchers_idle:_adapters", |call| async {
        adapters(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.run_watchers_idle:has_buffered_input",
        |call, key: Value| async {
            let runner = Live::argument(call, "runner");
            for adapter in adapters(&runner).await? {
                if holds(&runner, &adapter, &key).await? {
                    return Ok(true);
                }
            }
            let Some(chats) = known_state(&runner, "_sessions").await? else {
                return Ok(false);
            };
            match chats.make("get", [key]).await? {
                Some(chat) => has_queue(&chat).await,
                None => Ok::<_, HermesError>(false),
            }
        }
    ),
    flow!(
        "gateway.run_watchers_idle:any_buffered_input",
        |call, admitted: Set<Value>| async {
            let runner = Live::argument(call, "runner");
            let is_new = |key: &Value| !admitted.items.contains(key);
            for adapter in adapters(&runner).await? {
                if holds_any(&adapter, is_new).await? {
                    return Ok(true);
                }
            }
            let Some(chats) = known_state(&runner, "_sessions").await? else {
                return Ok(false);
            };
            for (key, chat) in pairs(&chats).await? {
                if let Some(chat) = chat.filter(|_| is_new(&key))
                    && has_queue(&chat).await?
                {
                    return Ok(true);
                }
            }
            Ok::<_, HermesError>(false)
        }
    ),
    flow!(
        "gateway.run_watchers_idle:idle_due",
        |call, key: Value, now: f64| async {
            let runner = Live::argument(call, "runner");
            let agent = Live::argument(call, "agent");
            let after: f64 = runner
                .function("gateway.run_watchers_idle:idle_policy_seconds", [&agent])
                .await?;
            if after <= 0.0 {
                return Ok(false);
            }
            let last: Option<Value> = agent.known_field("_last_activity_ts").await?;
            let Some(last) = last.filter(Value::is_number) else {
                return Ok(false);
            };
            if last.as_f64().is_none_or(|last| now - last < after) {
                return Ok(false);
            }
            let handled = state(&runner, STRETCHES, json!({})).await?;
            if handled.call::<Value>("get", [&key]).await? == last {
                return Ok(false);
            }
            let has_input = "gateway.run_watchers_idle:has_buffered_input";
            if runner.function(has_input, (&runner, &key)).await? {
                return Ok(false);
            }
            handled.call::<Value>("__setitem__", (key, last)).await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.run_watchers_idle:forget_stretches",
        |call, live_keys: Set<Value>| async {
            let runner = Live::argument(call, "runner");
            let Some(handled) = known_state(&runner, STRETCHES).await? else {
                return Ok(());
            };
            for key in values(&handled).await? {
                if !live_keys.items.contains(&key) {
                    handled.call::<Value>("pop", (key, Value::Null)).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!("gateway.run_watchers_idle:idle_admitted", |call| async {
        let (agent, history) = (
            Live::argument(call, "agent"),
            Live::argument(call, "history"),
        );
        // The agent of Codex makes its own history shorter.
        let does_itself = "agent.turn_context_compaction:_codex_native_auto_compaction";
        if is_true(&agent.function(does_itself, [&agent]).await?) {
            return Ok(false);
        }
        let time = "agent.turn_context_compaction:idle_reference_timestamp";
        let mut time: Value = agent.function(time, (&history, Value::Null)).await?;
        if !is_true(&time) {
            time = agent
                .known_field("_last_activity_ts")
                .await?
                .unwrap_or_default();
        }
        let now: f64 = agent.function(NOW, ()).await?;
        let last = time.as_f64().filter(|last| *last != 0.0).unwrap_or(now);
        let prompt: Option<Value> = agent.known_field("_cached_system_prompt").await?;
        let prompt = prompt.filter(is_true).unwrap_or_else(|| "".into());
        let admission = agent
            .made_by(
                "agent.turn_context_compaction:idle_compaction_admission",
                (&agent, &history, prompt, now - last),
            )
            .await?;
        Ok::<_, HermesError>(admission.is_some())
    })
    .keeps(&["history"]),
];

/// Whether somebody wrote while the chat works.
async fn has_queue(chat: &Live<'_>) -> Step<bool> {
    let queue = chat.child("conversation.queued_events").await?;
    match queue {
        Some(queue) => queue.is_true().await,
        None => Ok(false),
    }
}

/// Whether this adapter has a message of the chat that no answer took yet.
async fn holds(runner: &Live<'_>, adapter: &Live<'_>, key: &Value) -> Step<bool> {
    for name in BUFFERS {
        if let Some(buffer) = adapter.child(name).await?
            && buffer.call("__contains__", [key]).await?
        {
            return Ok(true);
        }
    }
    // An adapter collects the parts of a text under its own key, so only the message says which chat it is for.
    let Some(parts) = adapter.child("_pending_text_batches").await? else {
        return Ok(false);
    };
    for event in things(&parts.part_of("values", ()).await?).await? {
        if let Some(source) = event.child("source").await? {
            let of: Value = runner.call("_session_key_for_source", [source]).await?;
            if of == *key {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether this adapter has a message of any new chat.
async fn holds_any(adapter: &Live<'_>, is_new: impl Fn(&Value) -> bool) -> Step<bool> {
    let own = method(adapter, "holds_unadmitted_input").await?;
    for name in BUFFERS {
        if let Some(buffer) = adapter.child(name).await?
            && values(&buffer).await?.iter().any(&is_new)
        {
            return Ok(true);
        }
    }
    for name in [
        "_pending_text_batches",
        "_pending_text_batch_tasks",
        "_text_debounce",
    ] {
        if let Some(held) = adapter.child(name).await?
            && held.is_true().await?
        {
            return Ok(true);
        }
    }
    match own {
        Some(own) => Ok(is_true(&own.call("", ()).await?)),
        None => Ok(false),
    }
}
