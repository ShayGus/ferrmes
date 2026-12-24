//! Messages that come while the agent still works on another one. They wait here and become the next turn. More than one
//! photo, or more than one short text of the same person, become one turn.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::{Result, are_same, batches::joined, caught, is_cancelled, is_true, kept, shown, tag};
use crate::gateway::{
    delivery::python_text::{is_blank, len},
    python::{pattern, strip},
    rules::{
        Rule,
        live::Live,
        values::{AnyText, members},
    },
};

const STATES: &str = "_text_debounce";
const PENDING: &str = "_pending_messages";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base_media_flags:pad_inline_flags",
        &[".event.media_text_inlined", ".event.media_urls"],
        |call| {
            let flags: Option<Value> = call.maybe(".event.media_text_inlined").ok()?;
            padded(flags.as_ref(), &call.need(".event.media_urls")?)
        }
    ),
    flow!(
        "gateway.platforms.base:merge_pending_message_event",
        &[],
        |call, session_key: Value, merge_text: Value| async {
            let pending = Live::argument(call, "pending_messages");
            let event = Live::argument(call, "event");
            merge(&pending, &session_key, &event, is_true(&merge_text)).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._merge_caption",
        &[],
        |_call, existing_text: Option<String>, new_text: String| {
            with_caption(&existing_text.unwrap_or_default(), &new_text)
        }
    ),
    flow!(
        "gateway.platforms.base:coerce_plaintext_gateway_command",
        &[],
        |call| async { caught(read_restart(&Live::argument(call, "event")).await).map(drop) }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._text_debounce_store",
        &[],
        |call| async { states(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._is_queue_text_debounce_candidate",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            can_wait(&this, &this.given("event")).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._can_merge_text_debounce_events",
        &[],
        |call| async {
            let old = Live::argument(call, "existing");
            let event = Live::argument(call, "event");
            // A turn has room for only one quote.
            Ok(old.says("same_burst_sender", [&event]).await?
                && !old.says("reply_context_conflicts", [event]).await?)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._pending_takes_text",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let pending = this.given("pending");
            let both = (&pending, this.given("event"));
            Ok(this.says("_can_merge_text_debounce_events", both).await?
                && (kind_of(&pending).await? == "text" || pending.is_on("media_urls").await?))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._text_debounce_delay",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let states = this.part_of("_text_debounce_store", ()).await?;
            let Some(state) = states.make("get", [session_key]).await? else {
                return Ok(0.0);
            };
            let time = async |of: &Live<'_>, name: &str| of.field::<f64>(name).await;
            let quiet =
                time(&state, "last_ts").await? + time(&this, "_busy_text_debounce_seconds").await?;
            let longest = time(&state, "first_ts").await?
                + time(&this, "_busy_text_hard_cap_seconds").await?;
            let rest = quiet.min(longest) - now(&this).await?;
            Ok(rest.max(0.0))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._queue_text_debounce",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            hold(&this, &session_key, &this.given("event")).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._flush_text_debounce",
        &[],
        |call, session_key: Value, delay: Value| async {
            let this = Live::argument(call, "self");
            let work = async {
                this.other("asyncio:sleep").run("", [delay]).await?;
                this.run("_flush_text_debounce_now", [&session_key]).await
            };
            let done = work.await;
            let own = this.other("asyncio:current_task").later("", ()).await?;
            let states = this.part_of("_text_debounce_store", ()).await?;
            if let Some(state) = states.make("get", [session_key]).await? {
                let task = state.child("task").await?;
                if are_same(task.as_ref(), own.as_ref()).await? {
                    state.set("task", ()).await?;
                }
            }
            match done {
                Err(error) if is_cancelled(&error) => Ok(()),
                done => done,
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._flush_text_debounce_now",
        &[],
        |call, session_key: Value| async {
            release(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._discard_text_debounce",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let states = this.part_of("_text_debounce_store", ()).await?;
            if let Some(state) = states.make("pop", (&session_key, ())).await? {
                state.run("cancel_timer", ()).await?;
            }
            let discard = "gateway.session_ingress_burst:discard_busy_burst";
            this.other(discard).run("", (&this, session_key)).await
        }
    ),
    flow!(
        "gateway.platforms.base:TextDebounceState.cancel_timer",
        &[],
        |call| async {
            let Some(task) = Live::argument(call, "self").child("task").await? else {
                return Ok(());
            };
            if let Some(unless) = Live::optional(call, "unless")
                && task.same(&unless).await?
            {
                return Ok(());
            }
            if !task.says("done", ()).await? {
                task.run("cancel", ()).await?;
            }
            Ok(())
        }
    ),
];

/// The kind of a message, such as `photo`.
pub(super) async fn kind_of(event: &Live<'_>) -> Result<String> {
    let kind: Option<Value> = event.known_field("message_type").await?;
    let kind = kind.as_ref().and_then(|kind| kind.get("v"));
    Ok(kind.and_then(Value::as_str).unwrap_or_default().to_owned())
}

/// Whether the text already has the content of each file. An old event does not say it.
fn padded(flags: Option<&Value>, files: &Value) -> Vec<Value> {
    let mut flags = flags.and_then(members).map_or_else(Vec::new, Vec::clone);
    let count = members(files).map_or(0, Vec::len);
    flags.resize(flags.len().max(count), Value::Null);
    flags
}

pub(super) async fn flags(event: &Live<'_>) -> Result<Vec<Value>> {
    let flags: Option<Value> = event.known_field("media_text_inlined").await?;
    Ok(padded(flags.as_ref(), &event.field("media_urls").await?))
}

/// Adds a caption, but not a second time.
pub(in crate::gateway) fn with_caption(old: &str, new: &str) -> String {
    if old.is_empty() {
        new.to_owned()
    } else if old.split("\n\n").any(|known| strip(known) == strip(new)) {
        old.to_owned()
    } else {
        strip(&format!("{old}\n\n{new}")).to_owned()
    }
}

/// Puts a message into the place for the next turn. Photos join the message that waits there, and texts too when
/// `does_join` says it.
pub(super) async fn merge(
    pending: &Live<'_>,
    key: &Value,
    event: &Live<'_>,
    does_join: bool,
) -> Result<()> {
    let Some(old) = pending.make("get", [key]).await? else {
        return pending.run("__setitem__", (key, event)).await;
    };
    let (kind, new_kind) = (kind_of(&old).await?, kind_of(event).await?);
    let are_photos = kind == "photo" && new_kind == "photo";
    let has_files = event.is_on("media_urls").await?;
    let mut more = Vec::new();
    if has_files {
        old.set("media_text_inlined", flags(&old).await?).await?;
        more = flags(event).await?;
    }
    let AnyText(text) = event.field("text").await?;
    if are_photos || has_files || old.is_on("media_urls").await? {
        if are_photos || has_files {
            old.run("extend_media", [event]).await?;
            old.run("media_text_inlined.extend", [more]).await?;
        }
        if !text.is_empty() {
            let AnyText(old_text) = old.field("text").await?;
            old.set("text", with_caption(&old_text, &text)).await?;
        }
        old.run("absorb_turn_input", [event]).await?;
        // With two quotes, the first one stays.
        old.run("absorb_reply_context", [event]).await?;
        if kind == "photo" || new_kind == "photo" {
            let photo = old.other("gateway.platforms.base:MessageType.PHOTO");
            old.set("message_type", photo).await?;
        } else if kind == "text" && new_kind != "text" {
            old.set("message_type", event.part("message_type").await?)
                .await?;
        }
        return old.run("forget_pending_stt", ()).await;
    }
    if does_join && kind == "text" && new_kind == "text" {
        if !text.is_empty() {
            old.set("text", joined(&old, &text).await?).await?;
        }
        old.run("absorb_turn_input", [event]).await?;
        return old.run("absorb_reply_context", [event]).await;
    }
    pending.run("__setitem__", (key, event)).await
}

/// Reads "restart gateway" in a private chat as the command `/restart`. The agent cannot do it, because it runs in the
/// gateway that must end.
async fn read_restart(event: &Live<'_>) -> Result<()> {
    static RESTART: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^(?:please\s+)?restart\s+(?:(?:the\s+)?(?:hermes\s+)?gateway|hermes)[.!?\s]*$",
        )
    });
    let Some(event) = event.child("").await? else {
        return Ok(());
    };
    if kind_of(&event).await? != "text" {
        return Ok(());
    }
    let AnyText(text) = event.field("text").await?;
    let text = strip(&text);
    if text.is_empty() || text.starts_with('/') || !RESTART.is_match(text) {
        return Ok(());
    }
    let chat: Option<Value> = event.known_field("source.chat_type").await?;
    if chat == Some("dm".into()) {
        event.set("text", "/restart").await?;
    }
    Ok(())
}

async fn states<'a>(this: &Live<'a>) -> Result<Live<'a>> {
    kept(this, STATES, "builtins:dict").await
}

async fn now(any: &Live<'_>) -> Result<f64> {
    any.function("gateway.platforms.base:time.monotonic", ())
        .await
}

/// Whether a text waits a moment for the next one of the same person. The settings can say that a new message stops the
/// agent, and then nothing waits.
async fn can_wait(this: &Live<'_>, event: &Live<'_>) -> Result<bool> {
    let mode: Option<Value> = this.known_field("_busy_text_mode").await?;
    if mode != Some("queue".into())
        || kind_of(event).await? != "text"
        || event.is_on("internal").await?
        || event.says("is_command", ()).await?
    {
        return Ok(false);
    }
    let AnyText(text) = event.field("text").await?;
    if is_blank(&text) {
        return Ok(false);
    }
    let session: Option<Value> = event.known_field("session_key").await?;
    let session = session.map_or_else(|| "?".to_owned(), |session| shown(&session));
    let (tag, size) = (tag(this).await?, len(&text));
    tracing::debug!(
        "{tag} Queue-text debounce candidate accepted: session={session} text_len={size}"
    );
    Ok(true)
}

/// Keeps a text for a moment, and joins it with the one that waits already.
async fn hold(this: &Live<'_>, key: &Value, event: &Live<'_>) -> Result<()> {
    let states = this.part_of("_text_debounce_store", ()).await?;
    let fits = async |old: &Live<'_>| {
        this.says("_can_merge_text_debounce_events", (old, event))
            .await
    };
    let mut state = states.make("get", [key]).await?;
    if let Some(old) = &state
        && !fits(&old.part("event").await?).await?
    {
        // The text of another person is a turn of its own.
        this.run("_flush_text_debounce_now", [key]).await?;
        state = states.make("get", [key]).await?;
    }
    if let Some(old) = &state
        && !fits(&old.part("event").await?).await?
    {
        let pending = this.part(PENDING).await?;
        if let Some(waiting) = pending.make("get", [key]).await?
            && this.says("_pending_takes_text", (waiting, event)).await?
        {
            return merge(&pending, key, event, true).await;
        }
        // No place can take it without a wrong quote, so it waits for a turn of its own.
        let queued = old.part("queued").await?;
        if queued.is_true().await?
            && let Some(last) = queued.make("__getitem__", [-1]).await?
            && fits(&last).await?
        {
            return last.run("absorb_debounced_text", [event]).await;
        }
        return queued.run("append", [event]).await;
    }
    let time = now(this).await?;
    let state = if let Some(state) = state {
        state.run("event.absorb_debounced_text", [event]).await?;
        state.set("last_ts", time).await?;
        state
    } else {
        let state = new_state(this, event, time, json!([])).await?;
        states.run("__setitem__", (key, &state)).await?;
        state
    };
    state.run("cancel_timer", ()).await?;
    let delay: Value = this.call("_text_debounce_delay", [key]).await?;
    let work = this.later("_flush_text_debounce", (key, delay)).await?;
    let start = this.other("asyncio:create_task");
    state.set("task", start.later("", [work]).await?).await
}

async fn new_state<'a>(
    this: &Live<'a>,
    event: &Live<'_>,
    time: f64,
    queued: Value,
) -> Result<Live<'a>> {
    let class = this.other("gateway.platforms.base:TextDebounceState");
    let fields = json!({
        "event": event, "task": null, "first_ts": time, "last_ts": time, "queued": queued,
    });
    class.part_of_named("", (), fields).await
}

/// Ends the wait: the text goes into the place for the next turn, if it can.
async fn release(this: &Live<'_>, key: &Value) -> Result<bool> {
    let states = this.part_of("_text_debounce_store", ()).await?;
    let Some(state) = states.make("get", [key]).await? else {
        return Ok(false);
    };
    let own = this.other("asyncio:current_task").later("", ()).await?;
    state
        .run_named("cancel_timer", (), json!({"unless": own}))
        .await?;
    state.set("task", ()).await?;
    let event = state.part("event").await?;
    let pending = this.part(PENDING).await?;
    if let Some(waiting) = pending.make("get", [key]).await?
        && !this.says("_pending_takes_text", (waiting, &event)).await?
    {
        return Ok(false);
    }
    states.run("pop", (key, ())).await?;
    merge(&pending, key, &event, true).await?;
    // The next one waits now. It goes out after this turn.
    let queued = state.part("queued").await?;
    if let Some(next) = queued.items().await?.into_iter().next() {
        let rest = this.made_by("builtins:slice", (1, ())).await?;
        let rest = queued.make("__getitem__", [rest]).await?;
        let next = new_state(this, &next, now(this).await?, json!(rest)).await?;
        states.run("__setitem__", (key, next)).await?;
    }
    Ok(true)
}
