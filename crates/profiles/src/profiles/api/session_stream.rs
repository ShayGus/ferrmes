//! One turn in a saved chat as events: the client sees the text, the tools and the questions while the agent works.

use serde::Serialize;
use serde_json::{Map, Value, json, value::RawValue};
use uuid::Uuid;

use super::{
    bot_chat::{Given, given_away, is_pending},
    events::{Events, Named, PAUSE},
    results::fields,
    run_state::status_of,
    run_table::forget,
    run_work::{turn_end, unless_cancelled},
};
use crate::{
    profiles::http::{Halt, Made, ask, finish, is_a, later, or_python, part_of, readable, tell},
    python::{is_true as is_set, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Plain, Tuple},
    },
};

macro_rules! inner {
    ($name:literal) => {
        concat!(
            "gateway.platforms.api_server:APIServerAdapter._handle_session_chat_stream.<locals>.",
            $name
        )
    };
}
const TEXT: &str = inner!("_delta");
const TOOL: &str = inner!("_tool_progress");
const REMARK: &str = inner!("_commentary");
const WORK: &str = inner!("_run_and_signal");
const APPROVAL: &str = "gateway.platforms.api_server:APIServerAdapter._register_session_stream_approval.<locals>._approval_notify";

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_session_chat_stream",
        &[PAUSE],
        |call| Box::pin(async move { finish(stream(&call).await) }),
    )
    .in_step(),
    Rule::flow(TEXT, &[], |call| {
        Box::pin(async move { Some(Answer::result(text(&call).await)) })
    }),
    Rule::flow(TOOL, &[], |call| {
        Box::pin(async move { Some(Answer::result(tool(&call).await)) })
    }),
    Rule::flow(REMARK, &[], |call| {
        Box::pin(async move { Some(Answer::result(remark(&call).await)) })
    }),
    Rule::flow(WORK, &[], |call| {
        Box::pin(async move { finish(work(&call).await) })
    })
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._register_session_stream_approval",
        &[],
        |call| Box::pin(async move { finish(approval_callback(&call).await) }),
    ),
    Rule::flow(APPROVAL, &[], |call| {
        Box::pin(async move { finish(approval(&call).await) })
    }),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._drain_session_stream_task_on_disconnect",
        &[],
        |call| {
            Box::pin(async move {
                let is_kept: bool = call.get("shield_wait")?;
                let done = end_without_client(&call, is_kept).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._stream_through_live_bot_chat",
        &[],
        |call| Box::pin(async move { finish(stream_of_owner(&call).await) }),
    )
    .in_step(),
];

/// Puts an event into the queue of the stream, from any thread.
async fn put(call: &Call, name: &str, event: Value) -> Result<Value, HermesError> {
    tell::<Value>(call, "events", "enqueue", json!([name, event])).await?;
    Ok(Value::Null)
}

async fn text(call: &Call) -> Result<Value, HermesError> {
    let part: Value = call.get("delta").unwrap_or_default();
    if !is_set(&part) {
        return Ok(Value::Null);
    }
    let event = json!({"message_id": Object::argument("message_id"), "delta": part});
    put(call, "assistant.delta", event).await
}

async fn tool(call: &Call) -> Result<Value, HermesError> {
    let get = |name| call.get::<Value>(name).unwrap_or_default();
    let (kind, name, preview) = (get("event_type"), get("tool_name"), get("preview"));
    let message = Object::argument("message_id");
    let or = |value: Value, other: &str| if is_set(&value) { value } else { other.into() };
    match kind.as_str().unwrap_or_default() {
        "reasoning.available" => {
            let (name, text) = (or(name, "_thinking"), or(preview, ""));
            let event = json!({"message_id": message, "tool_name": name, "delta": text});
            put(call, "tool.progress", event).await
        }
        kind @ ("tool.started" | "tool.completed" | "tool.failed") => {
            let is_wrong = kind == "tool.completed" && is_set(&get("is_error"));
            let mut event = json!({
                "message_id": message, "tool_name": name, "preview": preview, "args": get("args"),
            });
            // Two calls of one tool at the same time can end in any order.
            let id = get("tool_call_id");
            if is_set(&id) {
                event["tool_call_id"] = id;
            }
            put(call, if is_wrong { "tool.failed" } else { kind }, event).await
        }
        _ => Ok(Value::Null),
    }
}

/// A remark of the agent between two steps. It is not a part of the answer.
async fn remark(call: &Call) -> Result<Value, HermesError> {
    let text: Value = call.get("text").unwrap_or_default();
    if text.as_str().is_none_or(|text| strip(text).is_empty()) {
        return Ok(Value::Null);
    }
    let is_old = is_set(&call.get("already_streamed").unwrap_or_default());
    let message = Object::argument("message_id");
    let event = json!({"message_id": message, "text": text, "already_streamed": is_old});
    put(call, "assistant.commentary", event).await
}

/// What the agent calls when it asks for a permission. The question has the id of the run, not the one of the chat, so
/// that an answer cannot go to another turn in the same chat.
async fn approval_callback(call: &Call) -> Result<Value, Halt> {
    let [id, events, message] = ["run_id", "events", "message_id"].map(Object::argument);
    let own = Live::argument(call, "self");
    own.call::<Value>("_run_approval_sessions.__setitem__", json!([id, id]))
        .await?;
    let known = json!({"self": own, "run_id": id, "events": events, "message_id": message});
    let callback = own.callback(APPROVAL, known, &["approval_data"]).await?;
    Ok(json!(callback))
}

async fn approval(call: &Call) -> Result<Value, Halt> {
    let [id, data] = ["run_id", "approval_data"].map(Object::argument);
    let make = Live::name(call, "gateway.platforms.api_server:_approval_request_event");
    let named = json!({"message_id": Object::argument("message_id")});
    let event: Value = make.call_named("", json!([id, data]), named).await?;
    let named = json!({"last_event": "approval.request", "approval": event});
    let own = Live::argument(call, "self");
    let state = json!([id, "waiting_for_approval"]);
    own.call_named::<Value>("_set_run_status", state, named)
        .await?;
    Ok(put(call, "approval.request", event).await?)
}

async fn stream(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let limit: Value = own.call("_concurrency_limited_response", ()).await?;
    if !limit.is_null() {
        return Ok(limit);
    }
    let request = json!([Object::argument("request")]);
    let nothing = || HermesError::new("builtins:TypeError", "there is no turn");
    let both = own.part_of("_prepare_session_chat", request).await?;
    let refusal: Value = both.value(1).await?;
    if !refusal.is_null() {
        return Ok(refusal);
    }
    let ctx = both.item(0).await?.ok_or_else(nothing)?;
    let args = json!([Object::argument("request"), ctx]);
    let answer: Value = own.call("_stream_through_live_bot_chat", args).await?;
    if !answer.is_null() {
        return Ok(answer);
    }
    let Plain(turn) = readable(both.value(0).await)?;
    let Started { id, task, queue } = begin(call, &ctx, &turn).await?;
    let get = |name| turn.get(name).cloned().unwrap_or_default();
    let events = Events::open(call, &get("session_id"), &get("gateway_session_key"), false).await?;
    let abandon = async |why: &str, is_kept: bool| {
        let named = json!({"interrupt_message": why, "shield_wait": is_kept});
        own.call_named::<Value>(
            "_drain_session_stream_task_on_disconnect",
            json!([id, task]),
            named,
        )
        .await
    };
    match send(call, &events, &queue).await {
        Ok(()) => {}
        Err(error) if error.class_name() == "CancelledError" => {
            abandon("SSE task cancelled", true).await?;
            tracing::info!("Session SSE task cancelled; drained live run {id}");
            return Err(error.into());
        }
        Err(error) if error.is_cancel() => return Err(error.into()),
        Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => {
            abandon("SSE client disconnected", false).await?;
            tracing::info!("Session SSE client disconnected; interrupted live run {id}");
        }
        Err(error) => {
            let kind = error.class_name();
            tracing::debug!("[api_server] session SSE stream error: {kind}");
        }
    }
    Ok(json!(events.response()))
}

/// A turn that works in its own task.
struct Started<'a> {
    /// The id of its run.
    id: String,
    task: Live<'a>,
    /// The queue of its events. `None` is the end.
    queue: Live<'a>,
}

/// The id of a run or of a message. It is longer than the ids of `/v1/responses`.
fn new_id(start: &str) -> String {
    format!("{start}_{}", Uuid::new_v4().simple())
}

async fn begin<'a>(
    call: &'a Call,
    ctx: &Live<'a>,
    turn: &Value,
) -> Result<Started<'a>, HermesError> {
    let own = Live::argument(call, "self");
    let get = |name| turn.get(name).cloned().unwrap_or_default();
    let choice = get("runtime_request");
    let source = choice.get("route_source").filter(|source| is_set(source));
    let named = json!({
        "requested_runtime": choice.get("requested").cloned().map(Plain),
        "route_source": source.cloned().unwrap_or_else(|| "global".into()),
        "model_lock": if is_set(&get("lock_active")) { "accepted" } else { "" },
    });
    let runtime: Value = own
        .call_named("_sanitize_runtime_metadata", (), named)
        .await?;
    let (message, id) = (new_id("msg"), new_id("run"));
    let chat = get("session_id");
    let events = Live::name(call, "gateway.platforms.api_server:_SessionEventQueue");
    let events = events.part_of("", json!([chat, id])).await?;
    // The run has its owner before anything else, so that no other profile can control it.
    let request = Object::argument("request");
    let owner: Value = own.call("_run_idempotency_scope", [request]).await?;
    own.call::<Value>("_run_owners.__setitem__", json!([id, owner]))
        .await?;
    let body = later(ctx, "get", json!(["body"]), json!({}));
    let model = json!(["model", part_of(&own, "_model_name")]);
    let named = json!({"session_id": chat, "model": later(body, "get", model, json!({}))});
    own.call_named::<Value>("_set_run_status", json!([id, "queued"]), named)
        .await?;
    let known = json!({"events": events, "message_id": message});
    let callback = async |name, parameters: &[&str]| {
        let callback = own.callback(name, known.clone(), parameters).await?;
        Ok::<_, HermesError>(json!(callback))
    };
    let approval: Value = own
        .call(
            "_register_session_stream_approval",
            json!([id, events, message]),
        )
        .await?;
    let known = json!({
        "self": own, "ctx": ctx, "events": events, "run_id": id, "message_id": message, "runtime_meta": runtime,
        "_delta": callback(TEXT, &["delta"]).await?,
        "_tool_progress": callback(TOOL, &["event_type", "tool_name", "preview", "args"]).await?,
        "_commentary": callback(REMARK, &["text"]).await?, "approval_notify": approval,
    });
    let work = own.callback(WORK, known, &[]).await?;
    let work = Made::by("operator:call", [work], json!({}));
    // `_run_agent` counts this turn for the end of the gateway, so it is not a task of a run.
    let start = Live::name(call, "asyncio:create_task");
    let nothing = || HermesError::new("builtins:TypeError", "there is no task");
    let task = start.later("", [work]).await?.ok_or_else(nothing)?;
    own.call::<Value>("_track_background_task", [&task]).await?;
    let queue = events.part("queue").await?;
    Ok(Started { id, task, queue })
}

/// Sends each event to the client until the turn is over.
async fn send(call: &Call, events: &Events<'_>, queue: &Live<'_>) -> Result<(), HermesError> {
    type Event = Option<Tuple<(String, Box<RawValue>)>>;
    let pause: Value = call.need(PAUSE).unwrap_or_default();
    let wait = Live::name(call, "asyncio:wait_for");
    loop {
        let next = json!([later(queue, "get", json!([]), json!({}))]);
        let event = wait.call_named::<Event>("", next, json!({"timeout": pause}));
        match event.await {
            Ok(None) => return Ok(()),
            Ok(Some(Tuple {
                items: (name, event),
            })) => events.send(&name, &Named::of(event).value()?).await?,
            Err(error) if error.is("builtins:TimeoutError") => events.keep_alive().await?,
            Err(error) => return Err(error),
        }
    }
}

/// The task of a turn.
struct Turn<'a> {
    call: &'a Call,
    own: Live<'a>,
    events: Live<'a>,
    id: String,
}

impl Turn<'_> {
    /// Puts an event into the queue after the ones that are there already.
    async fn put(&self, name: &str, event: Value) -> Result<(), HermesError> {
        let event = later(&self.events, "payload", json!([name, event]), json!({}));
        self.events.call::<Value>("queue.put", [event]).await?;
        Ok(())
    }

    async fn state(&self, status: &str, more: Value) -> Result<(), HermesError> {
        let state = json!([self.id, status]);
        let set = self.own.call_named::<Value>("_set_run_status", state, more);
        set.await.map(drop)
    }

    async fn run(&self, ctx: &Map<String, Value>) -> Result<(), Halt> {
        let Self { call, own, id, .. } = self;
        let get = |name: &str| ctx.get(name).cloned().unwrap_or_default();
        let (chat, message) = (get("session_id"), Object::argument("message_id"));
        let text = json!(Plain(get("user_message")));
        let start = json!({
            "user_message": {"role": "user", "content": text}, "runtime": Object::argument("runtime_meta"),
        });
        self.put("run.started", start).await?;
        self.state("running", json!({"last_event": "run.started"}))
            .await?;
        let start = json!({"message": {"id": message, "role": "assistant"}});
        self.put("message.started", start).await?;
        let read = "_conversation_history_for_session";
        let history = own.make(read, json!([chat])).await?;
        let mut named = fields(json!({
            "conversation_history": history, "stream_delta_callback": Object::argument("_delta"),
            "tool_progress_callback": Object::argument("_tool_progress"),
            "interim_assistant_callback": Object::argument("_commentary"), "active_run_id": id,
            "approval_notify_callback": Object::argument("approval_notify"), "approval_session_key": id,
        }));
        let more = or_python(ctx.get("run_kwargs").and_then(Value::as_object))?;
        let more = more
            .iter()
            .map(|(name, value)| (name.clone(), json!(Plain(value.clone()))));
        named.extend(more);
        let both = own.part_of_named("_run_agent", (), named.into()).await?;
        let (result, usage) = (both.item(0).await?, both.item(1).await?);
        // The last words of the agent can still be on their way from its thread.
        self.events.call::<Value>("flush", ()).await?;
        let known = turn_end(call, result.as_ref()).await?;
        let is_known = known.as_object().is_some_and(|known| !known.is_empty());
        let answer = known.get("final_response").cloned();
        let show = "gateway.platforms.api_server:_resolve_media_to_data_urls";
        let answer = json!([answer.unwrap_or_else(|| "".into())]);
        let answer: Value = ask(call, show, answer).await?;
        let (mut newest, mut messages) = (chat, json!([]));
        if let Some(result) = result.as_ref().filter(|_| is_known) {
            newest = result.call("get", json!(["session_id", newest])).await?;
            let all = json!([history, text, result]);
            messages = json!(own.part_of("_turn_transcript_messages", all).await?);
        }
        let choice = json!([Plain(get("runtime_request")), result, usage]);
        let runtime: Value = own.call("_effective_turn_runtime", choice).await?;
        // The result says how the turn ended: another client can stop it, and it can end before its work is done.
        let (status, more) = status_of(&known);
        let mut event = fields(json!({
            "session_id": newest, "message_id": message, "content": answer,
        }));
        event.extend(more.clone());
        event.insert("runtime".to_owned(), runtime.clone());
        self.put("assistant.completed", event.into()).await?;
        let mut event = fields(json!({"session_id": newest, "message_id": message}));
        event.extend(more.clone());
        let last = json!({"messages": messages, "usage": usage, "runtime": runtime});
        event.extend(fields(last));
        let last = format!("run.{status}");
        self.put(&last, event.into()).await?;
        // A client whose stream broke reads the answer from the run.
        let mut state = fields(json!({
            "session_id": newest, "output": answer, "usage": usage, "last_event": last,
        }));
        state.extend(more);
        self.state(status, state.into()).await?;
        Ok(())
    }

    async fn failed(&self, error: HermesError) -> Result<(), HermesError> {
        if error.class_name() == "CancelledError" {
            self.state("cancelled", json!({"last_event": "run.cancelled"}))
                .await?;
            return Err(error);
        }
        if error.is_cancel() {
            return Err(error);
        }
        let kind = error.class_name();
        tracing::error!("[api_server] session chat stream failed: {kind}");
        let hide = "gateway.platforms.api_server:_redact_api_error_text";
        let text: Value = ask(self.call, hide, json!([error])).await?;
        let state = json!({"error": text, "last_event": "run.failed"});
        self.state("failed", state).await?;
        self.put("error", json!({"message": text})).await
    }
}

/// The turn of a stream, in its own task.
async fn work(call: &Call) -> Result<Value, Halt> {
    let Plain(ctx) = or_python(call.get("ctx"))?;
    let ctx = or_python(ctx.as_object())?;
    let turn = Turn {
        call,
        own: Live::argument(call, "self"),
        events: Live::argument(call, "events"),
        id: or_python(call.get("run_id"))?,
    };
    let done = match turn.run(ctx).await {
        Ok(()) => Ok(()),
        Err(Halt::Done(answer)) => match answer.into_result() {
            Ok(_) => Ok(()),
            Err(error) => turn.failed(error).await,
        },
        Err(Halt::ForPython) => {
            let text = "the turn has no arguments";
            turn.failed(HermesError::new("builtins:TypeError", text))
                .await
        }
    };
    let tables = ["_active_run_agents", "_run_approval_sessions"];
    forget(call, &turn.id, &tables).await?;
    turn.events.call::<Value>("flush", ()).await?;
    turn.put("done", json!({})).await?;
    let end = [Value::Null];
    turn.events.call::<Value>("queue.put", end).await?;
    done?;
    Ok(Value::Null)
}

/// Nobody reads the events any more. The run can be controlled until the thread of its agent really ends.
async fn end_without_client(call: &Call, is_kept: bool) -> Result<(), HermesError> {
    let task = Live::argument(call, "task");
    let id = Object::argument("run_id");
    let agents = json!([id]);
    let agent = Live::argument(call, "self")
        .make("_active_run_agents.get", agents)
        .await?;
    // A task is its own end for the one who waits for it.
    let wait = async |how: &str| {
        let is_over: bool = task.says("done", ()).await?;
        if !is_over {
            unless_cancelled(ask(call, how, json!([task])).await)?;
        }
        Ok(())
    };
    let Some(agent) = agent else {
        let is_over: bool = task.says("done", ()).await?;
        if is_over {
            return Ok(());
        }
        task.call::<Value>("cancel", ()).await?;
        return wait("asyncio:ensure_future").await;
    };
    let why = Object::argument("interrupt_message");
    unless_cancelled(agent.call("interrupt", [why]).await)?;
    wait(if is_kept {
        "asyncio:shield"
    } else {
        "asyncio:ensure_future"
    })
    .await
}

/// The events of a turn that another program does. There is only one event with the whole answer.
struct OwnerEvents<'a> {
    call: &'a Call,
    events: &'a Events<'a>,
    chat: Value,
    run: String,
    count: u32,
}

impl OwnerEvents<'_> {
    async fn send(&mut self, name: &str, more: impl Serialize) -> Result<(), HermesError> {
        self.count += 1;
        let now: Value = ask(self.call, "time:time", json!([])).await?;
        let mut event = fields(json!(more));
        let all =
            json!({"session_id": self.chat, "run_id": self.run, "seq": self.count, "ts": now});
        event.extend(fields(all));
        self.events.send(name, &event).await
    }
}

async fn stream_of_owner(call: &Call) -> Result<Value, Halt> {
    let Some(Given { admitted, chat }) = given_away(call).await? else {
        return Ok(Value::Null);
    };
    let Plain(ctx) = or_python(call.get("ctx"))?;
    let get = |name| ctx.get(name).cloned().unwrap_or_default();
    let events = Events::open(call, &chat, &get("gateway_session_key"), false).await?;
    let stream = OwnerEvents {
        call,
        events: &events,
        chat,
        run: new_id("run"),
        count: 0,
    };
    match tell_owner(stream, admitted, get("user_message")).await {
        Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => {
            tracing::info!("Session SSE client disconnected while a live Bot Chat held the turn");
        }
        done => done?,
    }
    Ok(json!(events.response()))
}

async fn tell_owner(
    mut stream: OwnerEvents<'_>,
    admitted: Value,
    text: Value,
) -> Result<(), HermesError> {
    let start = json!({"user_message": {"role": "user", "content": text}, "runtime": {}});
    stream.send("run.started", start).await?;
    let own = Live::argument(stream.call, "self");
    let sign = part_of(stream.events.response(), "write");
    let sign = json!([sign, Bytes(b": keepalive\n\n".to_vec())]);
    let sign = Made::by("functools:partial", sign, json!({}));
    let record: Map<String, Value> = own
        .call_named(
            "_await_live_bot_chat_receipt",
            admitted,
            json!({"keepalive": sign}),
        )
        .await?;
    let get = |name| record.get(name).filter(|value| is_set(value)).cloned();
    let missing = |name| HermesError::new("builtins:KeyError", name);
    let id = record
        .get("delivery_id")
        .ok_or_else(|| missing("delivery_id"))?;
    let status = record.get("status").ok_or_else(|| missing("status"))?;
    if status == "settled" {
        let message = new_id("msg");
        let start = json!({"message": {"id": message, "role": "assistant"}});
        stream.send("message.started", start).await?;
        let answer = json!({
            "message_id": message, "content": get("reply").unwrap_or_else(|| "".into()), "delivery_id": id,
            "runtime": {},
        });
        stream.send("assistant.completed", answer).await?;
        let end = json!({"message_id": message, "delivery_id": id, "usage": {}, "runtime": {}});
        stream.send("run.completed", end).await?;
    } else if is_pending(status) {
        let wait = json!({"status": status, "delivery_id": id});
        stream.send("run.queued", wait).await?;
    } else {
        let text = || format!("Bot Chat delivery {}", str_of(status)).into();
        let error = json!({
            "message": get("error").unwrap_or_else(text), "code": get("reason").unwrap_or_else(|| status.clone()),
            "delivery_id": id,
        });
        stream.send("error", error).await?;
    }
    stream.send("done", json!({})).await
}
