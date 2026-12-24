//! The agents that work for clients of the HTTP interface: how many there are, their end when nobody waits for them or
//! when the gateway stops, and their questions for a permission.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::{Done, except},
    busy::made,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{in_new_thread, inside, is_dict, or_nothing, quiet, tell, wait_for},
};

macro_rules! server {
    ($name:literal) => {
        concat!("gateway.platforms.api_server:", $name)
    };
}
macro_rules! routes {
    ($name:literal) => {
        concat!(
            "gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin.",
            $name
        )
    };
}

const STOP: &str = server!("request_hard_interrupt");
const REAP: &str = server!("_reap_disconnected_agent_processes");
const IS_NEWEST: &str = server!("_reap_disconnected_agent_processes.<locals>._epoch_still_current");
const RUNS: &str = "_active_run_tasks";
const AGENTS: &str = "_active_run_agents";
const QUESTIONS: &str = "_run_approval_sessions";
const ASK: &str = routes!("_register_stream_approval.<locals>._approval_notify");
const END: &str = routes!("_register_stream_approval.<locals>._on_done");

const KEPT: &[&str] = &[
    "self",
    "agent",
    "agent_ref",
    "agent_task",
    "request",
    "stream_q",
    "fut",
    "approval_data",
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    flow!(
        server!("APIServerAdapter.active_agent_work_count"),
        |call| async {
            let count = count(&Live::argument(call, "self")).await;
            Ok(except(count)?.unwrap_or(0))
        }
    )
    .keeps(KEPT),
    flow!(
        server!("APIServerAdapter.interrupt_active_runs"),
        |call, reason: Value| async { stop_all(&Live::argument(call, "self"), &reason).await }
    )
    .keeps(KEPT),
    flow!(REAP, |call, source: Value| async {
        end_processes(&Live::argument(call, "agent"), source).await
    })
    .keeps(KEPT),
    inner!(IS_NEWEST, |call, _task_id: Value, _epoch: Value| async {
        let all = Live::name(call, server!("_TURN_PROCESS_EPOCHS"));
        let lock = all.other(server!("_TURN_PROCESS_EPOCH_LOCK"));
        let newest: Value = lock.hold("", all.call("get", [_task_id])).await?;
        // Without a row nobody else works there now.
        Ok(newest.is_null() || newest == _epoch)
    }),
    flow!(
        server!("_abandon_agent_task"),
        |call, reason: String, reap_source: Value, await_cancel: Value| async {
            let task = Live::argument(call, "agent_task");
            abandon(&task, &reason, reap_source, is_true(&await_cancel)).await
        }
    )
    .keeps(KEPT),
    flow!(
        routes!("_register_stream_approval"),
        |call, completion_id: Value, session_id: Value| async {
            let own = Live::argument(call, "self");
            let owner = made(
                "operator:call",
                &(inside(&own, "_run_idempotency_scope"), own.given("request")),
            );
            own.put("_run_owners", &completion_id, owner).await?;
            let chat = json!({"session_id": or_nothing(&session_id)});
            let start = (&completion_id, "running");
            own.call_named::<Value>("_set_run_status", start, chat)
                .await?;
            own.put(QUESTIONS, &completion_id, &completion_id).await?;
            let known = json!({
                "self": own, "completion_id": completion_id, "session_id": or_nothing(&session_id),
                "stream_q": Object::argument("stream_q"),
            });
            let ask = own.callback(ASK, known.clone(), &["approval_data"]).await?;
            let end = own.callback(END, known, &["fut"]).await?;
            Ok(Tuple { items: (ask, end) })
        }
    )
    .keeps(KEPT),
    inner!(ASK, |call, completion_id: Value, session_id: Value| async {
        let own = Live::argument(call, "self");
        let new = own.other(server!("_approval_request_event"));
        let args = (&completion_id, own.given("approval_data"));
        let event = new
            .part_of_named("", args, json!({"session_id": session_id}))
            .await?;
        let state = json!({"last_event": "approval.request", "approval": event});
        let args = (&completion_id, "waiting_for_approval");
        own.call_named::<Value>("_set_run_status", args, state)
            .await?;
        let item = Tuple {
            items: ("__approval__", event),
        };
        tell(&own.given("stream_q"), "put_threadsafe", [item]).await
    })
    .keeps(KEPT),
    inner!(END, |call, completion_id: Value| async {
        let own = Live::argument(call, "self");
        let old = (&completion_id, Value::Null);
        tell(&own, &format!("{QUESTIONS}.pop"), old).await?;
        let state = end_of(&own.given("fut")).await?;
        tell(&own, "_set_run_status", (&completion_id, state)).await?;
        tell(&own, "_release_run_owner_if_forgotten", [completion_id]).await
    })
    .keeps(KEPT),
];

/// The values of a dictionary, as a list of Python.
fn values(of: &Live<'_>, name: &str) -> Value {
    made("operator:call", &[inside(of, &format!("{name}.values"))])
}

/// For each run, whether its work is over.
async fn are_done(own: &Live<'_>) -> Done<Vec<bool>> {
    let is_done = made("operator:methodcaller", &["done"]);
    let all = made("builtins:map", &(is_done, values(own, RUNS)));
    own.function("builtins:list", [all]).await
}

/// The requests that start now, the turns, and the runs.
async fn count(own: &Live<'_>) -> Done<usize> {
    let waiting = own.known_field::<usize>("_pending_agent_requests").await?;
    let turns: usize = own.field("_inflight_agent_runs").await?;
    let runs = are_done(own).await?.into_iter().filter(|is_done| !is_done);
    Ok(waiting.unwrap_or(0) + turns + runs.count())
}

/// Stops the agents of all clients, because the gateway stops. Each agent counts once.
async fn stop_all(own: &Live<'_>, reason: &Value) -> Done<usize> {
    let runs: Vec<Value> = own.function("builtins:list", [inside(own, RUNS)]).await?;
    let done = are_done(own).await?;
    let mut open: Vec<Value> = own.function("builtins:list", [inside(own, AGENTS)]).await?;
    let runs = runs.into_iter().zip(done);
    open.extend(runs.filter(|(_, is_done)| !is_done).map(|(name, _)| name));
    let mark = own.other("gateway.platforms.api_server:_api_runs._mark_shutdown_interrupted_runs");
    tell(&mark, "", (own, made("builtins:set", &[open]))).await?;
    let all = [AGENTS, "_shutdown_interruptible_agents"].map(|name| values(own, name));
    let all = own
        .other("builtins:list")
        .part_of("", [made("itertools:chain", &all)])
        .await?;
    let ids = made("builtins:map", &(Object::name("builtins:id"), &all));
    let ids: Vec<u64> = own.function("builtins:list", [ids]).await?;
    let mut count = 0;
    for (place, id) in ids.iter().enumerate() {
        if ids[..place].contains(id) {
            continue;
        }
        let Some(agent) = all.item(place).await? else {
            continue;
        };
        let named = json!({"tool_reason": "gateway shutdown"});
        let stop = agent.other(STOP);
        match except(stop.call_named::<Value>("", (&agent, reason), named).await)? {
            Ok(is_stopped) => count += usize::from(is_true(&is_stopped)),
            Err(error) => tracing::debug!("[api_server] failed interrupting active agent: {error}"),
        }
    }
    Ok(count)
}

/// Ends the programs that a turn started and left behind, in a thread of its own. A newer turn in the same place keeps
/// its programs.
async fn end_processes(agent: &Live<'_>, source: Value) -> Done<()> {
    const BASE: &str = "_gateway_turn_process_baseline";
    let task = agent
        .known_field::<Value>("_gateway_turn_process_task_id")
        .await?;
    let Some(task) = task.filter(is_true) else {
        return Ok(());
    };
    if agent.child(BASE).await?.is_none() {
        return Ok(());
    }
    let turn = agent
        .known_field::<Value>("_gateway_turn_process_epoch")
        .await?;
    let is_newest = match turn.filter(|turn| !turn.is_null()) {
        Some(turn) => {
            let known = json!({"_task_id": task, "_epoch": turn});
            json!(agent.callback(IS_NEWEST, known, &[]).await?)
        }
        None => Value::Null,
    };
    let reap = Object::name("gateway.run:_reap_gateway_turn_processes");
    let place: String = str_of(&task).chars().take(12).collect();
    let args = vec![task, inside(agent, BASE)];
    let named = json!({"source": source, "is_still_current": is_newest});
    in_new_thread(
        agent,
        reap,
        args,
        named,
        &format!("api-turn-reaper-{place}"),
    )
    .await
}

/// Stops an agent whose client went away, with its programs, and ends its task.
async fn abandon(task: &Live<'_>, reason: &str, source: Value, waits: bool) -> Done<()> {
    let agent = match task.given_or_none("agent_ref") {
        Some(agent) if agent.is_true().await? => agent.item(0).await?,
        _ => None,
    };
    if let Some(agent) = agent {
        // The client stopped it, and not the person.
        let named = json!({"tool_reason": reason.to_lowercase()});
        let stop = agent.other(STOP);
        quiet(stop.call_named::<Value>("", (&agent, reason), named).await)?;
        let reap = agent.other(REAP);
        reap.call_named::<()>("", [&agent], json!({"source": source}))
            .await?;
    }
    if !task.call::<bool>("done", ()).await? {
        task.call::<Value>("cancel", ()).await?;
        if waits {
            // Its error is not one of this request.
            match wait_for(task).await {
                Err(error) if error.is_cancel() && error.class_name() != "CancelledError" => {
                    return Err(error);
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// How the work of an agent ended.
async fn end_of(work: &Live<'_>) -> Done<Value> {
    if work.call("cancelled", ()).await? {
        return Ok("cancelled".into());
    }
    if work.make("exception", ()).await?.is_some() {
        return Ok("failed".into());
    }
    let result = match work.make("result", ()).await? {
        Some(result) if result.is_true().await? => result.item(0).await?,
        _ => None,
    };
    match result {
        Some(result) if is_dict(&result).await? => {
            let state = "gateway.platforms.api_server_runs:terminal_run_status";
            result
                .other(state)
                .part_of("", [&result])
                .await?
                .value(0)
                .await
        }
        _ => Ok("completed".into()),
    }
}
