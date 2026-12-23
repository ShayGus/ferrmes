//! More messages of one person that come together while the chat has a turn. They wait here for a short time and become
//! one message of the queue.

use serde_json::{Value, json};

use super::own as ingress;
use crate::gateway::{
    busy::{NONE, Step, fields},
    commands::step::except,
    delivery::objects::shown,
    python::number,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{is_true, is_word},
    },
};

const FIRE: &str = "gateway.session_ingress_burst:_arm.<locals>.fire";
const FORGET: &str = "gateway.session_ingress_burst:_flush.<locals>.<lambda>";
const LATER: &str = "gateway.session_ingress_burst:when_returned_inputs_durable.<locals>.later";
const HELD: &str = "_shared_bursts";
const COMMITS: &str = "_shared_burst_commits";
const RELEASED: &str = "_uncommitted_inputs";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress_burst:_kind", |call| async {
        kind(
            &Live::argument(call, "adapter"),
            &Live::argument(call, "event"),
        )
        .await
    }),
    flow!(
        "gateway.session_ingress_burst:_state",
        |call, name: String| async { state(&Live::argument(call, "adapter"), &name).await }
    ),
    flow!("gateway.session_ingress_burst:_serial", |call| async {
        is_serial(&Live::argument(call, "adapter")).await
    }),
    flow!(
        "gateway.session_ingress_burst:holds_busy_burst",
        |call, session_key: Value| async {
            holds(&Live::argument(call, "adapter"), &session_key).await
        }
    ),
    flow!(
        "gateway.session_ingress_burst:burst_gate",
        |call, session_key: Value| async {
            let app = Live::argument(call, "adapter");
            let event = Live::argument(call, "event");
            if app.says("_shared_runtime_owns_input", [&event]).await? {
                return holds(&app, &session_key).await;
            }
            if event.says("get_command", ()).await? && is_serial(&app).await? {
                // The app went on before the queue had these messages. A command must come after them.
                let held = known(&app, HELD).await?;
                for route in names(held.as_ref()).await? {
                    if let Some(held) = &held {
                        let burst = held.part_of("__getitem__", [&route]).await?;
                        own(&app, "_flush").later("", (&app, route, burst)).await?;
                    }
                }
                for table in [COMMITS, RELEASED] {
                    let list = futures(&app, table).await?;
                    if list.length().await? > 0 {
                        own(&app, "asyncio.wait").make("", [list]).await?;
                    }
                }
            }
            Ok(false)
        }
    ),
    flow!(
        "gateway.session_ingress_burst:dispatch_busy_burst",
        |call, session_key: Value| async { dispatch(call, &session_key).await }
    ),
    flow!("gateway.session_ingress_burst:_accepted", |call| async {
        let app = Live::argument(call, "adapter");
        if is_serial(&app).await? {
            return Ok(());
        }
        let burst = Live::argument(call, "burst");
        let done = burst.child("done").await?;
        own(&app, "asyncio.shield").make("", [done]).await?;
        let is_taken: Value = burst.field("head._gateway_accepted").await?;
        Live::argument(call, "event")
            .set("_gateway_accepted", is_taken)
            .await
    }),
    flow!("gateway.session_ingress_burst:_track", |call| async {
        let app = Live::argument(call, "adapter");
        let task = Live::argument(call, "task");
        track(&app, &task).await?;
        Ok(task)
    }),
    flow!("gateway.session_ingress_burst:_arm", |call| async {
        let app = Live::argument(call, "adapter");
        let burst = Live::argument(call, "burst");
        if let Some(timer) = burst.child("timer").await? {
            timer.call::<Value>("cancel", ()).await?;
        }
        let (first, last): (f64, f64) = fields(&burst, &["first_ts", "last_ts"]).await?;
        let limits = ["_busy_text_debounce_seconds", "_busy_text_hard_cap_seconds"];
        let (wait, most): (Value, Value) = fields(&app, &limits).await?;
        let seconds = |value: &Value| number(value).unwrap_or_default();
        let now: f64 = own(&app, "time.monotonic").call("", ()).await?;
        let end = (last + seconds(&wait)).min(first + seconds(&most));
        let known = json!({
            "adapter": app, "session_key": app.given("session_key"), "burst": burst,
            "delay": (end - now).max(0.0),
        });
        let fire = app.callback(FIRE, known, &[]).await?;
        let timer = start(&app, fire).await?;
        track(&app, &timer).await?;
        burst.set("timer", timer).await
    }),
    flow!(FIRE, |call, delay: f64| async {
        let app = Live::argument(call, "adapter");
        own(&app, "asyncio.sleep")
            .call::<Value>("", [delay])
            .await?;
        let known = (&app, app.given("session_key"), app.given("burst"));
        let commit = own(&app, "_flush").later("", known).await?;
        own(&app, "asyncio.shield")
            .make("", [commit])
            .await
            .map(drop)
    })
    .keeps(&["burst"]),
    flow!(
        "gateway.session_ingress_burst:_flush",
        |call, session_key: Value| async { flush(call, &session_key).await }
    ),
    inner!(FORGET, |call, session_key: Value| async {
        let tails = Live::argument(call, "tails");
        super::delete_own(&tails, &session_key, &Live::argument(call, "task")).await
    })
    .keeps(&["tails"]),
    flow!(
        "gateway.session_ingress_burst:_commit",
        |call, session_key: Value| async {
            let app = Live::argument(call, "adapter");
            if let Some(before) = Live::optional(call, "previous") {
                wait_for(&app, &before).await?;
            }
            let head = Live::argument(call, "burst").part("head").await?;
            let named = json!({"durable": true});
            let send = ingress(&app, "dispatch_shared_busy");
            let done = send
                .call_named::<Value>("", (&app, head, &session_key), named)
                .await;
            let Err(error) = except(done)? else {
                return Ok(());
            };
            if !is_serial(&app).await? {
                return Err(error);
            }
            // Nobody waits for this message, so only the log gets the error.
            let name = shown(&app.field("name").await?);
            let (route, error) = (shown(&session_key), error.text());
            tracing::error!("[{name}] Busy burst for {route} was not queued: {error}");
            Ok(())
        }
    ),
    flow!("gateway.session_ingress_burst:_settle", |call| async {
        let done = Live::argument(call, "burst").part("done").await?;
        let task = Live::argument(call, "task");
        if done.call("done", ()).await? {
            return Ok(());
        }
        if task.call("cancelled", ()).await? {
            return done.call::<Value>("cancel", ()).await.map(drop);
        }
        match task.make("exception", ()).await? {
            Some(error) => done.call("set_exception", [error]).await,
            None => done.call("set_result", [Value::Null]).await,
        }
    }),
    flow!("gateway.session_ingress_burst:_undurable", |call| async {
        let app = Live::argument(call, "adapter");
        waiting(&app).await
    }),
    flow!(
        "gateway.session_ingress_burst:when_returned_inputs_durable",
        |call| async {
            let app = Live::argument(call, "adapter");
            let save = Live::argument(call, "persist");
            if app.child("_durable_persist").await?.is_some() {
                return app.set("_durable_persist", save).await;
            }
            if waiting(&app).await?.is_empty() {
                return save.call::<Value>("", ()).await.map(drop);
            }
            app.set("_durable_persist", save).await?;
            let later = app.callback(LATER, json!({"adapter": app}), &[]).await?;
            let task = start(&app, later).await?;
            track(&app, &task).await
        }
    ),
    flow!(LATER, |call| async {
        let app = Live::argument(call, "adapter");
        let work = async {
            loop {
                let list = waiting(&app).await?;
                if list.is_empty() {
                    return Ok(());
                }
                own(&app, "asyncio.wait").make("", [list]).await?;
            }
        };
        let done: Step<()> = work.await;
        let last = app
            .make("__dict__.pop", ("_durable_persist", Value::Null))
            .await?;
        done?;
        match last {
            Some(last) => last.call::<Value>("", ()).await.map(drop),
            None => Ok(()),
        }
    }),
    flow!(
        "gateway.session_ingress_burst:fence_held_burst",
        |call, session_key: Value| async {
            let app = Live::argument(call, "adapter");
            if let Some(held) = known(&app, HELD).await?
                && let Some(burst) = held.make("get", [session_key]).await?
            {
                burst
                    .set("head._burst_stop_epoch", app.given("epoch"))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress_burst:discard_busy_burst",
        |call, session_key: Value| async {
            let app = Live::argument(call, "adapter");
            let Some(held) = known(&app, HELD).await? else {
                return Ok(());
            };
            let Some(burst) = held.make("pop", (session_key, Value::Null)).await? else {
                return Ok(());
            };
            burst.call::<Value>("timer.cancel", ()).await?;
            let head = burst.part("head").await?;
            let named = json!({"discarded": true});
            own(&app, "settle_busy_arrival")
                .call_named::<Value>("", [head], named)
                .await?;
            if !burst.call::<bool>("done.done", ()).await? {
                burst.call::<()>("done.set_result", [Value::Null]).await?;
            }
            Ok(())
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_ingress_burst:{name}"))
}

/// A table of the adapter, when it has it.
async fn known<'a>(app: &Live<'a>, table: &str) -> Step<Option<Live<'a>>> {
    app.make("__dict__.get", [table]).await
}

/// A table of the adapter. It gets a new one when it does not have it.
async fn state<'a>(app: &Live<'a>, table: &str) -> Step<Live<'a>> {
    app.part_of("__dict__.setdefault", (table, json!({}))).await
}

async fn names(table: Option<&Live<'_>>) -> Step<Vec<Value>> {
    match table {
        Some(table) => table.function("builtins:list", [table]).await,
        None => Ok(Vec::new()),
    }
}

/// Whether two messages can become one: both pictures, or both texts.
async fn kind(app: &Live<'_>, event: &Live<'_>) -> Step<Option<&'static str>> {
    let (kind, is_internal): (Value, Value) = fields(event, &["message_type", "internal"]).await?;
    if is_word(&kind, "photo") && !is_true(&is_internal) {
        return Ok(Some("photo"));
    }
    let is_text = app
        .says("_is_queue_text_debounce_candidate", [event])
        .await?;
    Ok(is_text.then_some("text"))
}

/// Whether the app reads its messages one after the other, and waits after each one.
async fn is_serial(app: &Live<'_>) -> Step<bool> {
    app.is_on("serial_receive_loop").await
}

async fn holds(app: &Live<'_>, route: &Value) -> Step<bool> {
    for table in [HELD, COMMITS] {
        if let Some(table) = known(app, table).await?
            && table.call("__contains__", [route]).await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The futures in a table, as a list in Python.
async fn futures<'a>(app: &Live<'a>, table: &str) -> Step<Live<'a>> {
    let list = app.other("builtins:list");
    match known(app, table).await? {
        Some(found) if table == COMMITS => {
            let values = found.part_of("values", ()).await?;
            list.part_of("", [values]).await
        }
        Some(found) => list.part_of("", [found]).await,
        None => list.part_of("", NONE).await,
    }
}

/// All messages that the app gave and the queue does not have yet.
async fn waiting<'a>(app: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let mut all = Vec::new();
    if let Some(held) = known(app, HELD).await? {
        for route in names(Some(&held)).await? {
            let burst = held.part_of("__getitem__", [route]).await?;
            all.extend(burst.child("done").await?);
        }
    }
    for table in [COMMITS, RELEASED] {
        all.extend(futures(app, table).await?.items().await?);
    }
    let mut waiting = Vec::new();
    for future in all {
        if !future.call::<bool>("done", ()).await? {
            waiting.push(future);
        }
    }
    Ok(waiting)
}

/// Starts a task with the function of Rust.
async fn start<'a>(app: &Live<'a>, work: Option<Live<'a>>) -> Step<Live<'a>> {
    let missing = || HermesError::new("builtins:RuntimeError", "the task did not start");
    let work = work.ok_or_else(missing)?.later("", ()).await?;
    let task = own(app, "asyncio.create_task").later("", [work]).await?;
    task.ok_or_else(missing)
}

async fn track(app: &Live<'_>, task: &Live<'_>) -> Step<()> {
    app.call::<()>("_background_tasks.add", [task]).await?;
    let forget = app.part("_background_tasks.discard").await?;
    task.call("add_done_callback", [forget]).await
}

/// Waits for the end of a task, and not for its result.
async fn wait_for(app: &Live<'_>, task: &Live<'_>) -> Step<()> {
    let task = json!({"$set": [task]});
    own(app, "asyncio.wait").make("", [task]).await.map(drop)
}

async fn dispatch<'a>(call: &'a Call, route: &Value) -> Step<Option<Live<'a>>> {
    let app = Live::argument(call, "adapter");
    let event = Live::argument(call, "event");
    own(&app, "stamp_busy_arrival")
        .call::<Value>("", (&app, &event))
        .await?;
    let own_kind = kind(&app, &event).await?;
    let held = state(&app, HELD).await?;
    while let Some(burst) = held.make("get", [route]).await? {
        let first = burst.part("head").await?;
        if let Some(own_kind) = own_kind
            && kind(&app, &first).await? == Some(own_kind)
            && app
                .says("_can_merge_text_debounce_events", (&first, &event))
                .await?
        {
            let merge = app.other("gateway.platforms.base:merge_pending_message_event");
            let table = made_table(&app, route, &first).await?;
            let named = json!({"merge_text": own_kind == "text"});
            merge
                .call_named::<Value>("", (table, route, &event), named)
                .await?;
            burst.call::<()>("absorbed.append", [&event]).await?;
            own(&app, "note_busy_merged")
                .call::<Value>("", (first, &event))
                .await?;
            let now: f64 = own(&app, "time.monotonic").call("", ()).await?;
            burst.set("last_ts", now).await?;
            own(&app, "_arm")
                .call::<Value>("", (&app, route, &burst))
                .await?;
            return own(&app, "_accepted").make("", (&app, burst, event)).await;
        }
        // The other messages go first. This one takes the next place before anything waits.
        own(&app, "_flush").later("", (&app, route, burst)).await?;
    }
    let before = state(&app, COMMITS).await?.later("get", [route]).await?;
    if let Some(before) = &before {
        if own_kind.is_none() {
            wait_for(&app, before).await?;
        } else if !before.call::<bool>("done", ()).await? && is_serial(&app).await? {
            wait_for(&app, before).await?;
            return own(&app, "dispatch_busy_burst")
                .make("", (&app, event, route))
                .await;
        }
    }
    if own_kind.is_none() {
        return ingress(&app, "dispatch_shared_busy")
            .make("", (&app, event, route))
            .await;
    }
    let now: f64 = own(&app, "time.monotonic").call("", ()).await?;
    let main = own(&app, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let done = main.later("create_future", ()).await?;
    let burst = own(&app, "_Burst")
        .part_of("", (&event, done, now, now))
        .await?;
    held.put("", route, &burst).await?;
    own(&app, "_arm")
        .call::<Value>("", (&app, route, &burst))
        .await?;
    own(&app, "_accepted").make("", (&app, burst, event)).await
}

/// `{route: head}`. The names of a route are texts, so JSON can have them.
async fn made_table<'a>(app: &Live<'a>, route: &Value, head: &Live<'a>) -> Step<Live<'a>> {
    let table = app.other("builtins:dict").part_of("", ()).await?;
    table.put("", route, head).await?;
    Ok(table)
}

/// Gives the messages to the queue, one time, after the ones before them.
async fn flush<'a>(call: &'a Call, route: &Value) -> Step<Option<Live<'a>>> {
    let app = Live::argument(call, "adapter");
    let burst = Live::argument(call, "burst");
    if let Some(commit) = burst.child("commit").await? {
        return Ok(Some(commit));
    }
    let (held, tails) = (state(&app, HELD).await?, state(&app, COMMITS).await?);
    super::delete_own(&held, route, &burst).await?;
    if let Some(timer) = burst.child("timer").await? {
        let now = own(&app, "asyncio.current_task").later("", ()).await?;
        let is_timer = match now {
            Some(now) => now.same(&timer).await?,
            None => false,
        };
        if !is_timer {
            timer.call::<Value>("cancel", ()).await?;
        }
    }
    let before = tails.later("get", [route]).await?;
    let work = own(&app, "_commit")
        .later("", (&app, route, &burst, before))
        .await?;
    let commit = own(&app, "asyncio.create_task").later("", [work]).await?;
    let missing = || HermesError::new("builtins:RuntimeError", "the task did not start");
    let commit = commit.ok_or_else(missing)?;
    track(&app, &commit).await?;
    tails.put("", route, &commit).await?;
    burst.set("commit", &commit).await?;
    let known = json!({"tails": tails, "session_key": route});
    let forget = app.callback(FORGET, known, &["task"]).await?;
    commit.call::<()>("add_done_callback", [forget]).await?;
    let settle = own(&app, "_settle");
    let settle = crate::gateway::busy::partial(&app, (settle, burst), json!({})).await?;
    commit.call::<()>("add_done_callback", [settle]).await?;
    Ok(Some(commit))
}
