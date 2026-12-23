//! Joins the parts of a long message that a chat app sends as more than one message. Each part starts a short wait
//! again, and at its end all parts go to the agent as one message.

use serde_json::{Value, json};

use super::{Result, are_same, is_cancelled, tag};
use crate::gateway::{
    delivery::python_text::len,
    python::{float_text, number},
    rules::{
        Rule,
        live::Live,
        values::{AnyText, Dict},
    },
};

const BATCHES: &str = "_pending_text_batches";
const TASKS: &str = "_pending_text_batch_tasks";
const SETTINGS: &str = "config.extra";
const DELAY: &str = "_text_batch_delay_seconds";
const LONG_DELAY: &str = "_text_batch_split_delay_seconds";
const LONG_PART: &str = "_SPLIT_THRESHOLD";
const LAST_SIZE: &str = "_last_chunk_len";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._coerce_float_extra",
        &[SETTINGS],
        |call, key: String, default: f64, min_value: f64, max_value: Option<f64>| {
            let settings: Option<Option<Dict>> = call.maybe(SETTINGS).ok()?;
            let settings = settings.flatten().unwrap_or_default().0;
            let seconds = settings.get(&key).and_then(number);
            let seconds = seconds.filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
            let seconds = seconds.unwrap_or(default).max(min_value);
            match max_value {
                Some(most) if seconds > most => {
                    let (seconds, limit) = (float_text(seconds), float_text(most));
                    tracing::warn!("{key}={seconds} exceeds the {limit} ceiling; clamped");
                    most
                }
                _ => seconds,
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._configure_text_batch_delays",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let setting = async |key: &str, default: &str, most: &str, least: Option<Value>| {
                let default: Value = this.field(default).await?;
                let mut limits = json!({"max_value": this.field::<Value>(most).await?});
                if let Some(least) = least {
                    limits["min_value"] = least;
                }
                let read = this.call_named::<Value>("_coerce_float_extra", (key, default), limits);
                read.await
            };
            let delay = setting(
                "text_batch_delay_seconds",
                "_TEXT_BATCH_DEFAULT_DELAY_S",
                "_TEXT_BATCH_MAX_DELAY_S",
                None,
            )
            .await?;
            this.set(DELAY, &delay).await?;
            let long = setting(
                "text_batch_split_delay_seconds",
                "_TEXT_BATCH_DEFAULT_SPLIT_DELAY_S",
                "_TEXT_BATCH_MAX_SPLIT_DELAY_S",
                Some(delay),
            )
            .await?;
            this.set(LONG_DELAY, long).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._enqueue_text_event",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            add(&this, &this.given("event")).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._text_batch_delay_for",
        &[".pending._last_chunk_len", LONG_PART, DELAY, LONG_DELAY],
        |call, pending: Value| {
            let size: Option<i64> = match pending {
                Value::Null => None,
                _ => call.maybe(".pending._last_chunk_len").ok()?,
            };
            let is_long = size.unwrap_or_default() >= call.need::<i64>(LONG_PART)?;
            call.need::<Value>(if is_long { LONG_DELAY } else { DELAY })?
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._pop_text_batch",
        &[],
        |call, key: Value| async {
            let batches = Live::argument(call, "self").part(BATCHES).await?;
            batches.make("pop", (key, ())).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._dispatch_text_batch",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.run("handle_message", [this.given("event")]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._flush_text_batch_now",
        &[],
        |call, key: Value| async {
            let this = Live::argument(call, "self");
            match this.make("_pop_text_batch", [key]).await? {
                Some(event) => this.later("_dispatch_text_batch", [event]).await,
                None => this.other("asyncio:sleep").later("", [0]).await,
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._flush_text_batch",
        &[],
        |call, key: Value| async {
            let this = Live::argument(call, "self");
            let own = this.other("asyncio:current_task").later("", ()).await?;
            let tasks = this.part(TASKS).await?;
            let done = send(&this, &key, &tasks, own.as_ref()).await;
            let owner = tasks.later("get", [&key]).await?;
            if are_same(owner.as_ref(), own.as_ref()).await? {
                // Nothing waits for the task here.
                drop(tasks.later("pop", (key, ())).await?);
            }
            match done {
                Err(error) if is_cancelled(&error) => Ok(()),
                done => done,
            }
        }
    ),
];

/// Adds a part, and starts the wait again.
async fn add(this: &Live<'_>, event: &Live<'_>) -> Result<()> {
    if this.says("_drop_unresolved", [event]).await? {
        return Ok(());
    }
    let batches = this.part(BATCHES).await?;
    let key: Value = this.call("_text_batch_key", [event]).await?;
    // Two people can write in the same session. Each one has a batch.
    let slot = "gateway.platforms.base:text_batch_slot";
    let key: Value = this.function(slot, (&batches, key, event)).await?;
    let AnyText(text) = event.field("text").await?;
    let batch = if let Some(batch) = batches.make("get", [&key]).await? {
        if !text.is_empty() {
            batch.set("text", joined(&batch, &text).await?).await?;
        }
        if event.is_on("media_urls").await? {
            let mut flags = super::pending::flags(&batch).await?;
            flags.extend(super::pending::flags(event).await?);
            batch.set("media_text_inlined", flags).await?;
            batch.run("extend_media", [event]).await?;
        }
        batch.run("absorb_turn_input", [event]).await?;
        batch
    } else {
        batches.run("__setitem__", (&key, event)).await?;
        event.clone()
    };
    batch.set(LAST_SIZE, len(&text)).await?;
    let tasks = this.part(TASKS).await?;
    if let Some(task) = tasks.later("get", [&key]).await?
        && !task.says("done", ()).await?
    {
        task.run("cancel", ()).await?;
    }
    let work = this.later("_flush_text_batch", [&key]).await?;
    let task = this.other("asyncio:create_task").later("", [work]).await?;
    tasks.run("__setitem__", (key, task)).await
}

/// The text of an event and a new line with the other text. It is `gateway.platforms.helpers:append_text` of Hermes.
pub(super) async fn joined(event: &Live<'_>, text: &str) -> Result<String> {
    let AnyText(old) = event.field("text").await?;
    Ok(if old.is_empty() {
        text.to_owned()
    } else {
        format!("{old}\n{text}")
    })
}

/// Waits, and then sends all parts as one message.
async fn send(
    this: &Live<'_>,
    key: &Value,
    tasks: &Live<'_>,
    own: Option<&Live<'_>>,
) -> Result<()> {
    let batches = this.part(BATCHES).await?;
    let batch = batches.make("get", [key]).await?;
    let delay: Value = this.call("_text_batch_delay_for", [batch]).await?;
    this.other("asyncio:sleep").run("", [delay]).await?;
    // A cancel that comes after the end of the wait arrives only at the next wait. A new part has a new task then, and
    // the batch belongs to that one.
    let owner = tasks.later("get", [key]).await?;
    if owner.is_some() && !are_same(owner.as_ref(), own).await? {
        return Ok(());
    }
    let Some(event) = this.make("_pop_text_batch", [key]).await? else {
        return Ok(());
    };
    let AnyText(text) = event.field("text").await?;
    let hidden = "gateway.platforms.base:hash_for_log";
    let hidden: String = this.function(hidden, [key]).await?;
    let (tag, size) = (tag(this).await?, len(&text));
    tracing::info!("{tag} Flushing text batch {hidden} ({size} chars)");
    // A new part can cancel this task, but not the turn that begins now.
    let work = this.later("_dispatch_text_batch", [event]).await?;
    this.other("asyncio:shield").run("", [work]).await
}
