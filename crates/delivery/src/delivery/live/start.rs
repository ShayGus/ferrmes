//! The start of a live text, and what the agent puts into its queue. The agent works in a thread of its own, so it only
//! puts something into the queue and goes on.

use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{super::objects::put as put_field, Result, caught, state::State};
use crate::{
    delivery::values::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const REASON: &str = "Approval";
const PLACEHOLDER: &str = "gateway.stream_consumer:_DEFAULT_BOUNDARY_PLACEHOLDER";
/// A chat app limits how often a person can edit. An edit does not wait longer than this for it.
const MOST_WAIT: f64 = 5.0;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.__init__",
        &[],
        |call| async { set_up(call).await }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.finish",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if let Some(text) = Live::optional(call, "final_text") {
                put(&this, marked("_FINAL_TEXT", text)).await?;
            }
            put(&this, mark("_DONE")).await
        }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.on_delta",
        &[],
        |call, text: Value| async {
            let this = Live::argument(call, "self");
            match text {
                // The agent uses a tool now.
                Value::Null => this.call("on_segment_break", ()).await,
                text if is_true(&text) => put(&this, text).await,
                _ => Ok(()),
            }
        }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.on_segment_break",
        &[],
        |call| async { put(&Live::argument(call, "self"), mark("_NEW_SEGMENT")).await }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.on_commentary",
        &[],
        |call, text: Value| async { put_marked(call, "_COMMENTARY", &text).await }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.on_tool_progress",
        &[],
        |call, line: Value| async { put_marked(call, "_TOOL_PROGRESS", &line).await }
    ),
    plain!(
        "gateway.stream_consumer:GatewayStreamConsumer.accepts_tool_progress",
        &["_use_native_streaming"],
        |call| call.need::<Value>("_use_native_streaming")?
    ),
    plain!(
        "gateway.stream_consumer:GatewayStreamConsumer._reopen_seed_pending",
        &[
            "_use_native_streaming",
            "_awaiting_reopen_after_boundary",
            "_native_stream_opened",
        ],
        |call| {
            let is = |name| call.need::<bool>(name);
            is("_use_native_streaming")?
                && is("_awaiting_reopen_after_boundary")?
                && !is("_native_stream_opened")?
        }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.request_reopen_seed",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if this.says("_reopen_seed_pending", ()).await? {
                put(&this, mark("_REOPEN_SEED")).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.flush_pending_sync",
        &[],
        |call, timeout: Value| async {
            let this = Live::argument(call, "self");
            let most: f64 = this.function("builtins:float", [timeout]).await?;
            let event = this.other("gateway.stream_consumer:threading.Event");
            let event = event.part_of("", ()).await?;
            if caught(put(&this, marked("_FLUSH", &event)).await)?.is_err() {
                return Ok(Value::Bool(false));
            }
            let most = json!({"timeout": most.max(0.0)});
            event.call_named("wait", (), most).await
        }
    ),
    flow!(
        "gateway.stream_consumer:GatewayStreamConsumer.close_for_approval_prompt",
        &[],
        |call, placeholder: Value, reason: Value, reopen: Value| async {
            let this = Live::argument(call, "self");
            let waiter = waiter(&this).await?;
            if !this.is_on("_use_native_streaming").await? {
                waiter.call::<()>("set_result", [true]).await?;
                return Ok(json!(waiter));
            }
            let or = |value: Value, other: Value| if is_true(&value) { value } else { other };
            let placeholder = or(placeholder, json!(Object::name(PLACEHOLDER)));
            for (name, value) in [
                ("_boundary_placeholder", placeholder),
                ("_boundary_reason", or(reason, json!(REASON))),
                ("_boundary_reopen", json!(is_true(&reopen))),
            ] {
                this.set(name, value).await?;
            }
            let flag = this.other("builtins:dict").part_of("", ()).await?;
            put_field(&flag, "cancelled", false).await?;
            let items = (mark("_APPROVAL_BOUNDARY"), &waiter, &flag);
            put(&this, Tuple { items }).await?;
            let items = (waiter, flag);
            Ok(json!(Tuple { items }))
        }
    ),
];

/// Sets all fields of a new object.
async fn set_up(call: &Call) -> Result<()> {
    let this = Live::argument(call, "self");
    let settings = if let Some(settings) = Live::optional(call, "config") {
        settings
    } else {
        let class = this.other("gateway.stream_consumer:StreamConsumerConfig");
        class.part_of("", ()).await?
    };
    let queue = this.other("gateway.stream_consumer:queue.Queue");
    let queue = queue.part_of("", ()).await?;
    let goes_on = if let Some(goes_on) = Live::optional(call, "run_still_current") {
        goes_on
    } else {
        // A function that always says yes.

        let yes = this.other("functools:partial");
        yes.part_of("", (Object::name("builtins:bool"), true))
            .await?
    };
    let must_finish: Option<Value> = this
        .given("adapter")
        .known_field("REQUIRES_EDIT_FINALIZE")
        .await?;
    let mut state = State {
        turn_id: Uuid::new_v4().to_string().into(),
        // An adapter of a test has a value of another kind here.
        adapter_requires_finalize: must_finish == Some(Value::Bool(true)),
        max_flood_retry_seconds: MOST_WAIT,
        edit_supported: true,
        boundary_reason: Some(REASON.to_owned()),
        ..State::default()
    };
    state.reset_message();
    let mut fields = state.fields();
    let given = |name: &str| json!(Object::argument(name));
    for (name, value) in [
        ("adapter", given("adapter")),
        ("chat_id", given("chat_id")),
        ("metadata", given("metadata")),
        ("cfg", json!(settings)),
        ("_on_new_message", given("on_new_message")),
        ("_on_before_finalize", given("on_before_finalize")),
        ("_initial_reply_to_id", given("initial_reply_to_id")),
        ("_run_still_current", json!(goes_on)),
        ("_queue", json!(queue)),
        ("_boundary_placeholder", json!(Object::name(PLACEHOLDER))),
        // The gateway sets it to `false` when the agent does not give the final answer in parts.
        ("stream_deltas_enabled", json!(true)),
        (
            "_current_edit_interval",
            settings.field("edit_interval").await?,
        ),
    ] {
        fields.insert(name.to_owned(), value);
    }
    this.call("__dict__.update", [fields]).await
}

/// Gets its result when the live text did what the thread asked for. A thread without an event loop waits in another way.
async fn waiter<'a>(this: &Live<'a>) -> Result<Live<'a>> {
    let events = this.other("gateway.stream_consumer:asyncio.get_running_loop");
    let waiter = match events.part_of("", ()).await {
        Ok(events) => events.later("create_future", ()).await?,
        Err(error) if error.is("builtins:RuntimeError") => {
            let class = this.other("gateway.stream_consumer:concurrent.futures.Future");
            class.later("", ()).await?
        }
        Err(error) => return Err(error),
    };
    waiter.ok_or_else(|| HermesError::new("builtins:TypeError", "there is no future"))
}

fn mark(name: &str) -> Object {
    Object::name(&format!("gateway.stream_consumer:{name}"))
}

fn marked<T>(name: &str, value: T) -> Tuple<(Object, T)> {
    Tuple {
        items: (mark(name), value),
    }
}

async fn put(this: &Live<'_>, item: impl Serialize) -> Result<()> {
    this.call("_queue.put", [item]).await
}

async fn put_marked(call: &Call, name: &str, text: &Value) -> Result<()> {
    if is_true(text) {
        put(&Live::argument(call, "self"), marked(name, text)).await?;
    }
    Ok(())
}
