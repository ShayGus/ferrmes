//! The background tasks of the gateway. A task that fails starts again, but not for ever.

use serde_json::{Value, json};

use super::{CLOCK, gateway, is_running, module, own};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::{quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const TASKS: &str = "_background_tasks";
const DONE: &str = gateway!("_spawn_supervised.<locals>._done");
const AGAIN: &str = gateway!("_spawn_supervised.<locals>._done.<locals>._respawn");
/// What a new start of a task needs from the last one.
const GIVEN: [&str; 6] = [
    "self",
    "coro_factory",
    "name",
    "restart",
    "on_spawn",
    "on_give_up",
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_retain_background_task"), &[], |call| {
        Box::pin(async move { Some(Answer::result(keep(&call).await)) })
    }),
    Rule::flow(gateway!("_track_task_in"), &[], |call| {
        Box::pin(async move {
            let tasks = Live::argument(&call, "tasks");
            Some(Answer::result(keep_in(&call, &tasks).await))
        })
    }),
    Rule::flow(gateway!("_request_clean_exit"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let end = async {
                own.set("_exit_cleanly", true).await?;
                own.set("_exit_reason", Object::argument("reason")).await?;
                own.call::<Value>("_shutdown_event.set", ()).await?;
                Ok(Value::Null)
            };
            Some(Answer::result(end.await))
        })
    }),
    Rule::plain(gateway!("_supervised_backoff"), &[], |call| {
        let attempt: u32 = call.get("attempt")?;
        Some(Answer::from(json!(2_u32.pow(attempt.min(6)).min(60))))
    }),
    Rule::flow(gateway!("_spawn_supervised"), &[], |call| {
        Box::pin(async move { Some(Answer::result(spawn(&call).await)) })
    }),
    Rule::flow(DONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(ended(&call).await)) })
    }),
    Rule::flow(AGAIN, &[], |call| {
        Box::pin(async move { Some(Answer::result(again(&call).await)) })
    })
    .in_step(),
];

/// Python drops a task that nobody has. So the gateway has each one until it ends.
async fn keep(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if let Some(tasks) = own.child(TASKS).await?
        && tasks.is_one_of(&["builtins:set"]).await?
    {
        return keep_in(call, &tasks).await;
    }
    let tasks = own.other("builtins:set").part_of("", ()).await?;
    own.set(TASKS, &tasks).await?;
    keep_in(call, &tasks).await
}

async fn keep_in(call: &Call, tasks: &Live<'_>) -> Result<Value, HermesError> {
    let task = Live::argument(call, "task");
    tasks.call::<Value>("add", [&task]).await?;
    task.call::<Value>("add_done_callback", [part_of(tasks, "discard")])
        .await?;
    Ok(json!(task))
}

/// Starts a task that lives as long as the gateway. Each start has a new context, so the task does not take the profile
/// or the room of the code that started it.
async fn spawn(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let start: f64 = ask(call, CLOCK, json!([])).await?;
    let work = later(
        Object::argument("coro_factory"),
        "__call__",
        json!([]),
        json!({}),
    );
    let task = Live::name(call, module!("Context")).part_of("", ()).await?;
    let run = json!([Object::name("asyncio:create_task"), work]);
    let task = task.part_of("run", run).await?;
    // The gateway sleeps when it has no work. This task is not work.
    task.set("_hermes_supervised_watcher", true).await?;
    own.call::<Value>("_retain_background_task", [&task])
        .await?;
    if let Some(tell) = Live::optional(call, "on_spawn") {
        // The caller must know the new task at once, or it starts a second one.
        quiet(tell.call::<Value>("", [&task]), |error| {
            let kind = error.class_name();
            tracing::debug!("on_spawn callback for {} raised ({kind})", name(call));
        })
        .await?;
    }
    let mut known = given(&GIVEN);
    known["_attempt"] = json!(Object::argument("_attempt"));
    known["_started"] = json!(start);
    let done = own.callback(DONE, known, &["t"]).await?;
    task.call::<Value>("add_done_callback", [done]).await?;
    Ok(json!(task))
}

/// These arguments of the call, for a function in the function.
fn given(names: &[&str]) -> Value {
    let pair = |name: &&str| ((*name).to_owned(), json!(Object::argument(name)));
    Value::Object(names.iter().map(pair).collect())
}

fn name(call: &Call) -> String {
    call.get("name").unwrap_or_default()
}

/// The end of a task. An end without an error is what the task wants. After an error it starts again, each time a bit
/// later. Too many errors in a short time end this.
async fn ended(call: &Call) -> Result<Value, HermesError> {
    let (own, task) = (own(call), Live::argument(call, "t"));
    own.call::<Value>(&format!("{TASKS}.discard"), [&task])
        .await?;
    if says(&task, "cancelled").await? {
        return Ok(Value::Null);
    }
    let Some(error) = task.make("exception", ()).await? else {
        return Ok(Value::Null);
    };
    let name = name(call);
    let kind: String = error.field("__class__.__name__").await?;
    tracing::error!("Supervised task {name} died: {kind}");
    let Truth(may_restart) = call.get("restart").unwrap_or_default();
    if !(may_restart && is_running(&own).await?) {
        return Ok(Value::Null);
    }
    let now: f64 = ask(call, CLOCK, json!([])).await?;
    let start: f64 = call.get("_started").unwrap_or_default();
    let healthy: f64 = own.field("_SUPERVISED_HEALTHY_SECS").await?;
    let attempt: u32 = call.get("_attempt").unwrap_or_default();
    // An error after a long good time is a new one.
    let attempt = if now - start >= healthy { 0 } else { attempt };
    let most: u32 = own.field("_MAX_SUPERVISED_RESTARTS").await?;
    if attempt >= most {
        tracing::error!(
            "Supervised task {name} died {attempt} times in rapid succession (each within {healthy}s of restart) — \
             giving up restarts"
        );
        if let Some(tell) = Live::optional(call, "on_give_up") {
            quiet(tell.call::<Value>("", [&name]), |error| {
                let kind = error.class_name();
                tracing::debug!("on_give_up callback for {name} raised ({kind})");
            })
            .await?;
        }
        return Ok(Value::Null);
    }
    let mut known = given(&GIVEN);
    known["effective_attempt"] = json!(attempt);
    known["backoff"] = own.call("_supervised_backoff", [attempt]).await?;
    let again = own.callback(AGAIN, known, &[]).await?;
    let work = later(again, "__call__", json!([]), json!({}));
    let run = json!([Object::name("asyncio:create_task"), work]);
    let task = later(made(module!("Context"), json!([])), "run", run, json!({}));
    own.call::<Value>("_retain_background_task", [task]).await?;
    Ok(Value::Null)
}

async fn again(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let backoff = Object::argument("backoff");
    ask::<Value>(call, "asyncio:sleep", json!([backoff])).await?;
    if is_running(&own).await? {
        let attempt: u32 = call.get("effective_attempt").unwrap_or_default();
        let mut named = given(&["restart", "on_spawn", "on_give_up"]);
        named["_attempt"] = json!(attempt + 1);
        let args = json!([Object::argument("coro_factory"), Object::argument("name")]);
        own.make_named("_spawn_supervised", args, named).await?;
    }
    Ok(Value::Null)
}
