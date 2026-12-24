//! Guards of the gateway: a turn that does nothing for too long, errors of the network that nobody caught, and a stop
//! that another program planned.

use serde_json::{Value, json};

use super::super::tools::{or_log, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made, values},
    python::{number, str_of},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Object, is_true},
    },
};

const REAP: &str = "gateway.run:_reap_gateway_turn_processes";
const SHOW: &str = "gateway.run:_dump_wedged_turn_stacks";
const GIVE_UP: &str = "gateway.run:_abandon_timed_out_gateway_turn";
const CLOCK: &str = "gateway.run:time.monotonic";
const IS_NETWORK: &str = "gateway.run:_is_transient_network_error";
const TURN: &[&str] = &[
    "agent_holder",
    "process_baseline",
    "worker_done",
    "timeout_fired",
    "cleanup_lock",
    "is_still_current",
];

/// Errors of a connection that the next try repairs.
const NETWORK: [&str; 13] = [
    "TimedOut",
    "NetworkError",
    "ReadError",
    "WriteError",
    "ConnectError",
    "ConnectTimeout",
    "ReadTimeout",
    "WriteTimeout",
    "PoolTimeout",
    "RemoteProtocolError",
    "ServerDisconnectedError",
    "ClientConnectorError",
    "ClientOSError",
];

/// Functions that only a thread with a turn has.
const WORK: [&str; 9] = [
    "run_conversation",
    "run_sync",
    "_run_sync_with_timeout_lifecycle",
    "finalize_turn",
    "end_turn",
    "run_in_session",
    "_hmwa_resolve_session",
    "_hmwa_prepare_turn",
    "_handle_message_with_agent",
];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(REAP, |call, task_id: Value, source: Value| async {
        // A chat without an id has the same empty id as programs of others.
        let Some(task) = some(&task_id).map(str_of) else {
            return Ok(json!(0));
        };
        let end = "terminal_backends.process_registry:process_registry.kill_started_since";
        let end = Live::name(call, end);
        let source_name = str_of(&source);
        if let Some(is_current) = Live::optional(call, "is_still_current") {
            match except(is_current.says("", ()).await)? {
                Ok(true) => {}
                Ok(false) => {
                    tracing::debug!(
                        "Skipping reap for turn {task} ({source_name}): a newer turn already claimed this session; it \
                         owns its own baseline."
                    );
                    return Ok(json!(0));
                }
                Err(_) => tracing::debug!(
                    "is_still_current check failed for turn {task} ({source_name}); reaping anyway"
                ),
            }
        }
        let known = (task_id, Object::argument("process_baseline"));
        let count = end.call_named("", known, json!({"source": source})).await;
        let Ok(count): Done<Value> = except(count)? else {
            tracing::warn!("Failed to reap background processes for turn {task} ({source_name})");
            return Ok(json!(0));
        };
        if is_true(&count) {
            tracing::warn!(
                "Reaped {} background process(es) created by abandoned turn {task} ({source_name})",
                str_of(&count)
            );
        }
        Ok(count)
    })
    .keeps(&["process_baseline", "is_still_current"]),
    flow!(SHOW, |call, task_id: Value| async {
        let near = Live::name(call, "gateway.run:sys._current_frames");
        or_log(show_threads(&near, &str_of(&task_id)).await, "Wedged-turn stack dump failed").map(drop)
    }),
    flow!(GIVE_UP, |call, task_id: Value| async {
        give_up(&Live::argument(call, "timeout_fired"), task_id).await
    })
    .keeps(TURN),
    flow!(
        "gateway.run:_watch_gateway_turn_inactivity",
        |call, task_id: Value, timeout: f64, poll_interval: f64| async {
            let worker = Live::argument(call, "worker_done");
            if is_idle(&worker, timeout, poll_interval.max(0.01)).await? {
                let mut named = json!({"task_id": task_id});
                for name in TURN {
                    named[name] = json!(Object::argument(name));
                }
                let give_up = worker.other(GIVE_UP);
                give_up.call_named::<Value>("", (), named).await?;
            }
            Ok(())
        }
    )
    .keeps(TURN),
    flow!(IS_NETWORK, |call| async {
        let error = Live::argument(call, "exc");
        Ok(chain_of(&error).await?.iter().any(|name| NETWORK.contains(&name.as_str())))
    })
    .keeps(&["exc"]),
    flow!("gateway.run:_gateway_loop_exception_handler", |call| async {
        let (run, context) = (Live::argument(call, "loop"), Object::argument("context"));
        let place = Live::argument(call, "context");
        if let Some(error) = place.make("get", ["exception"]).await?
            && run.function::<bool>(IS_NETWORK, [&error]).await?
        {
            let name = task_name(&place).await?;
            let class: String = error.field("__class__.__name__").await?;
            let text: String = error.function("builtins:str", [&error]).await?;
            tracing::warn!(
                "Gateway swallowed transient network error from {name}: {class}: {text}"
            );
            return Ok(());
        }
        tell(&run, "default_exception_handler", [context]).await
    })
    .keeps(&["loop", "context"]),
    flow!(
        "gateway.run:_run_planned_stop_watcher",
        |call, poll_interval: Value| async {
            let stop = Live::argument(call, "stop_event");
            let find = "gateway.status:_get_planned_stop_marker_path";
            let marker: HermesPath = stop.function(find, ()).await?;
            while !stop.call::<bool>("is_set", ()).await? {
                match except(is_planned(&stop, &marker).await)? {
                    Ok(true) => return Ok(()),
                    Ok(false) => {}
                    Err(error) => {
                        tracing::debug!("Planned-stop watcher tick error: {}", error.text());
                    }
                }
                tell(&stop, "wait", [&poll_interval]).await?;
            }
            Ok(())
        }
    )
    .keeps(&["stop_event", "runner", "loop", "shutdown_handler"]),
];

/// The names of the classes of an error and of the errors that it comes from.
async fn chain_of(error: &Live<'_>) -> Done<Vec<String>> {
    const LONGEST: usize = 12;
    let mut names = Vec::new();
    let mut seen = Vec::new();
    let mut next = Some(error.part("").await?);
    while let Some(error) = next {
        let id: Value = error.function("builtins:id", [&error]).await?;
        if seen.contains(&id) || seen.len() == LONGEST {
            break;
        }
        seen.push(id);
        names.push(error.field("__class__.__name__").await?);
        next = match error.child("__cause__").await? {
            Some(cause) => Some(cause),
            None => error.child("__context__").await?,
        };
    }
    Ok(names)
}

/// The name of the task that had the error.
async fn task_name(place: &Live<'_>) -> Done<String> {
    let mut found = None;
    for key in ["future", "task"] {
        if found.is_none() {
            found = place.later("get", [key]).await?;
        }
    }
    let Some(task) = found else {
        return Ok("<unknown task>".into());
    };
    let name = match task.child("get_name").await? {
        Some(name) => quiet(name.call::<String>("", ()).await)?,
        None => None,
    };
    let name = match name {
        Some(name) => name,
        None => task.function("builtins:repr", [&task]).await?,
    };
    Ok(Some(name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "<unknown task>".into()))
}

/// Writes down where each thread with a turn is. After the stop of the turn nobody can see this any more.
async fn show_threads(near: &Live<'_>, task: &str) -> Done<()> {
    const MOST: usize = 8;
    const LINES: usize = 25;
    let own: Value = near.function("threading:get_ident", ()).await?;
    let frames = near.part_of("", ()).await?;
    let ids: Vec<Value> = near.function("builtins:list", [&frames]).await?;
    let stacks = made("operator:methodcaller", &["values"]);
    let stacks = made("operator:call", &(stacks, &frames));
    let stacks = made(
        "builtins:map",
        &(Object::name("traceback:format_stack"), stacks),
    );
    let stacks: Vec<Vec<String>> = near.function("builtins:list", [stacks]).await?;
    let names = made("operator:attrgetter", &["ident", "name"]);
    let names = made("builtins:map", &(names, made("threading:enumerate", &NONE)));
    let names: Dictionary = near.function("builtins:dict", [names]).await?;
    let mut count = 0;
    for (id, stack) in ids.iter().zip(&stacks) {
        let is_turn = |line: &String| WORK.iter().any(|name| line.contains(name));
        if *id == own || !stack.iter().any(is_turn) {
            continue;
        }
        count += 1;
        if count > MOST {
            tracing::error!(
                "Wedged-turn stack dump for task {task} truncated: more than 8 candidate threads"
            );
            break;
        }
        let end = stack[stack.len().saturating_sub(LINES)..].concat();
        let name = names.get(id).map_or_else(|| "?".into(), str_of);
        tracing::error!(
            "Wedged-turn stack dump (task={task} thread={name} ident={}):\n{end}",
            str_of(id)
        );
    }
    if count == 0 {
        tracing::error!(
            "Wedged-turn stack dump for task {task}: no thread with turn-machinery frames found (worker may have \
             already exited)"
        );
    }
    Ok(())
}

/// The agent of a turn. It is not there yet while the turn starts.
async fn agent_of<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    let holder = near.given("agent_holder");
    if holder.is_true().await? {
        holder.item(0).await
    } else {
        Ok(None)
    }
}

/// Waits until the turn ends or until it did nothing for `limit` seconds. This works in a thread of its own, also when
/// nothing else in the gateway moves.
async fn is_idle(worker: &Live<'_>, limit: f64, pause: f64) -> Done<bool> {
    let clock = async || worker.function::<f64>(CLOCK, ()).await;
    // Before the agent says what it does, the time of the whole turn counts.
    let mut start = clock().await?;
    // The time that the computer sleeps does not count.
    let meter = worker.other("gateway.run:AwakeIdleMeter");
    let meter = meter.part_of("", ()).await?;
    while !worker.says("wait", [pause]).await? {
        let now = clock().await?;
        let mut idle = now - start;
        if let Some(agent) = agent_of(worker).await?
            && let Some(said) = quiet(idle_of(&agent, &meter).await)?.flatten()
        {
            idle = said;
            start = now - idle;
        }
        if idle >= limit {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The seconds since the last work of an agent, if the agent says it.
async fn idle_of(agent: &Live<'_>, meter: &Live<'_>) -> Done<Option<f64>> {
    let Some(ask) = agent.child("get_activity_summary").await? else {
        return Ok(None);
    };
    let state = ask.part_of("", ()).await?;
    let [idle]: [Value; 1] = values(&state, &["seconds_since_activity"]).await?;
    let Some(idle) = number(&idle) else {
        return Ok(None);
    };
    meter.call("measure", [idle.max(0.0)]).await.map(Some)
}

/// Stops one turn that does nothing any more, and the programs that it started. `false` means that the turn ended
/// before.
async fn give_up(fired: &Live<'_>, task: Value) -> Done<bool> {
    let claim = async {
        let is_over = fired.given("worker_done").says("is_set", ()).await?
            || fired.says("is_set", ()).await?;
        if !is_over {
            tell(fired, "set", ()).await?;
        }
        Ok(!is_over)
    };
    if !fired.given("cleanup_lock").hold("", claim).await? {
        return Ok(false);
    }
    // The stop lets the thread go on, so this look comes first.
    fired.function::<Value>(SHOW, [&task]).await?;
    if let Some(agent) = agent_of(fired).await? {
        let [reason, tool] = [
            "_INTERRUPT_REASON_TIMEOUT",
            "_INTERRUPT_TOOL_REASON_TIMEOUT",
        ]
        .map(|name| Object::name(&format!("gateway.run:{name}")));
        let stop = fired.other("gateway.run:request_hard_interrupt");
        let stop = stop.call_named::<Value>("", (&agent, reason), json!({"tool_reason": tool}));
        or_log(stop.await, "Timed-out agent interrupt failed")?;
        let count = "hermes_cli.observability.shared_metrics_process:record_watchdog_turn_abort";
        fired.function::<Value>(count, [&agent]).await?;
    }
    let named = json!({
        "source": "gateway_turn_timeout",
        "is_still_current": Object::argument("is_still_current"),
    });
    let end = fired.other(REAP);
    let known = (&task, Object::argument("process_baseline"));
    if except(end.call_named::<Value>("", known, named).await)?.is_err() {
        tracing::warn!(
            "Failed to reap background processes for timed-out turn {}",
            str_of(&task)
        );
    }
    Ok(true)
}

/// Starts the normal end of the gateway when another program planned it. Windows has no signal for this. `false` means
/// that there is no plan for this program.
async fn is_planned(stop: &Live<'_>, marker: &HermesPath) -> Done<bool> {
    if !marker.path.exists() {
        return Ok(false);
    }
    let run = stop.given("runner");
    if run.is_on("_draining").await? || !run.is_on("_running").await? {
        return Ok(false);
    }
    // The plan can be for a program that ended before. This question also removes such an old plan.
    let is_own = "gateway.status:planned_stop_marker_targets_self";
    if !stop.function::<bool>(is_own, ()).await? {
        return Ok(false);
    }
    let end = (Object::argument("shutdown_handler"), Value::Null);
    tell(&stop.given("loop"), "call_soon_threadsafe", end).await?;
    Ok(true)
}
