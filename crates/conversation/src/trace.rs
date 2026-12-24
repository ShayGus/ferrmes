//! `agent.stream_diag`: the time of each step of a turn, in one line of the log. `agent.completion_notices.awaiting`:
//! which notices of programs in the background are on their way.

use std::collections::HashMap;

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    loose::{Float, to_text},
    rules::{
        Rule,
        live::Live,
        macros::plain,
        values::{Tuple, is_true},
    },
    step::{Step, log_error, new},
};

const TRACE: &str = "agent.stream_diag:TURN_TRACE";
const MODULE: &str = "agent.stream_diag";
/// How many turns can wait with a trace.
const MOST_WAITING: usize = 512;

pub(super) const RULES: &[Rule] = &[
    function!(
        "agent.stream_diag:_best_effort.<locals>.wrap.<locals>.guarded",
        |call| {
            // The trace helps to find faults, so a fault of its own must not stop a turn.
            let default: Value = call.get("default").unwrap_or_default();
            let Tuple { items: args }: Tuple<Vec<Value>> = call.get("args")?;
            let named: Value = call.get("kwargs")?;
            let work = Live::argument(&call, "fn");
            match work.make_named("", args, named).await {
                Err(error) if error.is_cancel() => Err(error),
                Ok(done) => Ok(json!(done)),
                Err(error) => {
                    let name = work.field::<String>("__name__").await;
                    async {
                        let text = format!("timing diagnostic {} failed", name?);
                        log_error(&work, MODULE, "debug", &text, &error).await?;
                        Ok(default)
                    }
                    .await
                }
            }
        }
    ),
    function!("agent.stream_diag:TurnTrace.__init__", |call| {
        let start: Option<Float> = call.get("t0")?;
        let chat: Value = call.get("session_id")?;
        let trace = Live::argument(&call, "self");
        async {
            let start = match start {
                Some(start) => start.0,
                None => clock(&trace).await?,
            };
            trace.set("t0", start).await?;
            trace.set("session_id", chat).await?;
            trace.set("marks", json!({"received": start})).await?;
            trace.set("notes", json!({})).await?;
            trace.set("logged", false).await?;
            trace.set("owner", Value::Null).await
        }
        .await
    }),
    function!("agent.stream_diag:TurnTrace.mark", |call| {
        let (hop, notes): (String, Value) = (call.get("hop")?, call.get("notes")?);
        let trace = Live::argument(&call, "self");
        mark(&trace, &hop, notes).await.map(|()| json!(trace))
    }),
    function!("agent.stream_diag:TurnTrace.span", |call| {
        let (name, start): (String, Float) = (call.get("name")?, call.get("started")?);
        let notes: Map<String, Value> = call.get("notes")?;
        span(&Live::argument(&call, "self"), &name, start.0, notes).await
    }),
    function!("agent.stream_diag:TurnTrace.line", |call| {
        line(&Live::argument(&call, "self")).await
    }),
    function!("agent.stream_diag:turn_trace_begin", |call| {
        let (hop, chat): (String, Value) = (call.get("hop")?, call.get("session_id")?);
        let variable = Live::name(&call, TRACE);
        async {
            if let Some(trace) = variable.make("get", ()).await? {
                let marks: Map<String, Value> = trace.field("marks").await?;
                if !marks.contains_key(&hop) {
                    return trace.call::<Value>("mark", [hop]).await.map(drop);
                }
            }
            let trace = new_trace(&variable, &chat).await?;
            variable.part_of("set", [&trace]).await?;
            trace.call::<Value>("mark", [hop]).await.map(drop)
        }
        .await
    }),
    crate::rules::macros::inner!(
        "agent.stream_diag:claimed_turn_trace",
        |call, session_id: Value| async {
            let variable = Live::name(call, TRACE);
            let key = new("builtins:str", [variable.given("admission_id")], json!({}));
            let waiting = variable.other("agent.stream_diag:_parked");
            let trace = match waiting.make("pop", (key, Value::Null)).await? {
                Some(trace) => trace,
                None => new_trace(&variable, &session_id).await?,
            };
            trace.call::<Value>("mark", ["claimed"]).await?;
            crate::step::bound_with(call, TRACE, &trace, &trace).await
        }
    ),
    function!("agent.stream_diag:park_turn_trace", |call| {
        let trace = Live::argument(&call, "trace");
        let waiting = trace.other("agent.stream_diag:_parked");
        async {
            let key: String = trace.function("builtins:str", [trace.given("key")]).await?;
            waiting.put("", key, &trace).await?;
            for _ in MOST_WAITING..waiting.length().await? {
                waiting
                    .call_named::<Value>("popitem", (), json!({"last": false}))
                    .await?;
            }
            Ok(())
        }
        .await
    }),
    function!("agent.stream_diag:turn_trace_mark", |call| {
        let (hop, notes): (String, Value) = (call.get("hop")?, call.get("notes")?);
        match Live::name(&call, TRACE).make("get", ()).await {
            Ok(Some(trace)) => trace
                .call_named::<Value>("mark", [hop], notes)
                .await
                .map(drop),
            done => done.map(drop),
        }
    }),
    function!("agent.stream_diag:turn_trace_span", |call| {
        let (name, notes): (String, Value) = (call.get("name")?, call.get("notes")?);
        let start: Float = call.get("started")?;
        match Live::name(&call, TRACE).make("get", ()).await {
            Ok(Some(trace)) => trace
                .call_named::<Value>("span", json!([name, start.0]), notes)
                .await
                .map(drop),
            done => done.map(drop),
        }
    }),
    function!("agent.stream_diag:turn_trace_await", |call| {
        let (name, hop): (String, String) = (call.get("span")?, call.get("hop")?);
        let near = Live::argument(&call, "awaitable");
        async {
            let start = clock(&near).await?;
            // It gives the work itself, and Python waits for it in the same task.
            let done = near
                .other("operator:getitem")
                .make("", json!([[&near], 0]))
                .await?;
            let has_length = match &done {
                Some(done) => near.function("builtins:hasattr", (done, "__len__")).await?,
                None => false,
            };
            let rows = match &done {
                Some(done) if has_length => json!(done.length().await?),
                _ => json!("-"),
            };
            let span = near.other("agent.stream_diag:turn_trace_span");
            span.call_named::<Value>("", json!([name, start]), json!({"rows": rows}))
                .await?;
            near.function::<Value>("agent.stream_diag:turn_trace_mark", [hop])
                .await?;
            Ok(done.map(|done| json!(done)))
        }
        .await
    }),
    plain!(
        "agent.completion_notices.awaiting:_owner",
        &[],
        |call, evt: Value| { owner(&evt) }
    ),
    function!("agent.completion_notices.awaiting:take_ready", |call| {
        let wait: Float = call.get("timeout")?;
        take_ready(&Live::argument(&call, "queue"), wait.0).await
    }),
    function!("agent.completion_notices.awaiting:release", |call| {
        let near = Live::argument(&call, "events");
        async {
            if !near.is_true().await? {
                return Ok(());
            }
            let events: Vec<Value> = near.function("builtins:list", [&near]).await?;
            count(&near, &events, -1).await?;
            let unmark = near.other("agent.subagents.background:unmark_copy_held");
            for index in 0..events.len() {
                unmark.call::<Value>("", [copy_of(&near, index)]).await?;
            }
            Ok(())
        }
        .await
    }),
    plain!(
        "agent.completion_notices.awaiting:_notifies",
        &[
            ".s.notify_on_complete",
            ".s.watch_patterns",
            ".s._watch_disabled",
        ],
        |call| {
            let need = |name: &str| call.need::<Value>(name).as_ref().is_some_and(is_true);
            need(".s.notify_on_complete")
                || need(".s.watch_patterns") && !need(".s._watch_disabled")
        }
    ),
];

async fn clock(near: &Live<'_>) -> Step<f64> {
    near.function::<Float>("agent.stream_diag:time.monotonic", ())
        .await
        .map(|now| now.0)
}

async fn new_trace<'a>(near: &Live<'a>, chat: &Value) -> Step<Live<'a>> {
    let class = near.other("agent.stream_diag:TurnTrace");
    class
        .part_of_named("", (), json!({"session_id": chat}))
        .await
}

/// The first time of a step stays.
async fn mark(trace: &Live<'_>, hop: &str, notes: Value) -> Step<()> {
    trace
        .call::<Value>("marks.setdefault", (hop, clock(trace).await?))
        .await?;
    trace.call("notes.update", [notes]).await
}

async fn span(trace: &Live<'_>, name: &str, start: f64, notes: Map<String, Value>) -> Step<()> {
    let time = milliseconds(clock(trace).await? - start);
    let mut all = Map::new();
    all.insert(format!("{name}_ms"), time.into());
    all.extend(notes);
    trace.call("notes.update", [all]).await
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a turn is much shorter than 292 million years"
)]
fn milliseconds(seconds: f64) -> i64 {
    (seconds * 1000.0).round_ties_even() as i64
}

/// The line of the log: when each step was, after the message came.
async fn line(trace: &Live<'_>) -> Step<String> {
    const HOPS: [&str; 15] = [
        "received",
        "admitted",
        "claimed",
        "inbound",
        "resolved",
        "session_loaded",
        "prepared",
        "worker_start",
        "agent_ready",
        "prompt_start",
        "prompt_built",
        "http_send",
        "headers",
        "first_chunk",
        "first_delta",
    ];

    let marks: HashMap<String, f64> = trace.field("marks").await?;
    let start: f64 = trace.field("t0").await?;
    if let (Some(start), Some(end)) = (marks.get("prompt_start"), marks.get("prompt_built")) {
        trace
            .put("notes", "prompt_build_ms", milliseconds(end - start))
            .await?;
    }
    let notes: Map<String, Value> = trace.field("notes").await?;
    let hops = HOPS.iter().filter_map(|hop| {
        let time = marks.get(*hop)?;
        Some(format!("{hop}={}", milliseconds(time - start)))
    });
    let hops = hops.collect::<Vec<_>>().join(" ");
    let notes: Vec<_> = notes
        .iter()
        .map(|(name, note)| format!("{name}={}", to_text(note)))
        .collect();
    let chat: Value = trace.field("session_id").await?;
    let chat = if is_true(&chat) {
        to_text(&chat)
    } else {
        "-".to_owned()
    };
    let line = format!(
        "session={chat} {hops} (ms since received) {}",
        notes.join(" ")
    );
    Ok(line.trim_end().to_owned())
}

/// The task that started the program of a notice.
fn owner(event: &Value) -> String {
    let owner = &event["owner_task_id"];
    if is_true(owner) {
        to_text(owner)
    } else {
        String::new()
    }
}

/// Counts the notices of each task that nobody has given to a chat yet.
async fn count(near: &Live<'_>, events: &[Value], change: i64) -> Step<()> {
    let on_way = near.other("agent.completion_notices.awaiting:_in_flight");
    let work = async {
        for owner in events.iter().map(owner).filter(|owner| !owner.is_empty()) {
            let count = on_way.call::<i64>("get", (&owner, 0)).await? + change;
            if count > 0 {
                on_way.put("", &owner, count).await?;
            } else {
                on_way.part_of("pop", (&owner, Value::Null)).await?;
            }
        }
        Ok(())
    };
    near.other("agent.completion_notices.awaiting:_in_flight_lock")
        .hold("", work)
        .await
}

/// The number of the copy of a result that belongs to this notice.
fn copy_of(events: &Live<'_>, index: usize) -> Value {
    let event = new("operator:getitem", json!([events, index]), json!({}));
    new(
        "agent.subagents.background:completion_copy_id",
        [event],
        json!({}),
    )
}

/// Takes all notices. In the same step it counts them, so that nobody closes their task before they arrive.
async fn take_ready(queue: &Live<'_>, wait: f64) -> Step<Value> {
    let work = async {
        let is_empty = queue.call::<usize>("_qsize", ()).await? == 0;
        if is_empty && wait > 0.0 {
            queue.call::<Value>("not_empty.wait", [wait]).await?;
        }
        let waiting = queue.part("queue").await?;
        let all = queue.other("builtins:list").part_of("", [&waiting]).await?;
        waiting.call::<()>("clear", ()).await?;
        let events: Vec<Value> = all.field("").await?;
        if !events.is_empty() {
            queue.call::<Value>("not_full.notify_all", ()).await?;
            count(queue, &events, 1).await?;
            let hold = queue.other("agent.subagents.background:mark_copy_held");
            for index in 0..events.len() {
                hold.call::<Value>("", [copy_of(&all, index)]).await?;
            }
        }
        Ok(json!(all))
    };
    queue.hold("not_empty", work).await
}
