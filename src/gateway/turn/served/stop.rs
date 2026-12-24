//! Stops the turns of a profile when its gateway ends. A turn in a program of its own can go on for the next gateway.

use serde_json::{Value, json};

use super::{super::tools::tell, REFUSAL, known_items, own, owners};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const STOPPING: &str = "Profile stopping";
const SHUTDOWN: &str = "gateway shutdown";
const GENERATION: &str = "event_stream.execution.get";
const WAITS: &str = "gateway.run:_AGENT_PENDING_SENTINEL";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_runtime:managed_turn_count", |call| async {
        let run = Live::argument(call, "runner");
        let count = "gateway.session_runtime_workers:uncounted_runtime_work";
        run.function::<Value>(count, [&run]).await
    }),
    turn!(
        "gateway.run_runtime:stop_authority_turns",
        |call, in_process: bool, reason: Value| async {
            let owner = Live::argument(call, "authority");
            let goes_on = owner.is_on("_stop_hands_off").await?;
            let mut count = Box::pin(stop_workers(&owner, goes_on, &reason)).await?;
            if in_process {
                count += Box::pin(stop_agents(&owner, &reason)).await?;
            }
            Ok(count)
        }
    ),
    turn!(
        "gateway.run_runtime:_latch_shutdown_stop",
        |call, sid: Value, generation: Value| async {
            let owner = Live::argument(call, "authority");
            latch(&owner, &sid, &generation, Some(&STOPPING.into())).await
        }
    ),
    turn!(
        "gateway.run_runtime:fire_latched_stop",
        |call, session_id: Value, generation: Value| async {
            let owner = Live::argument(call, "authority");
            let causes = owner.child("pending_stop_causes").await?;
            let cause: Option<Tuple<(Value, Value)>> = match causes {
                Some(causes) => causes.call("pop", (session_id, Value::Null)).await?,
                None => None,
            };
            let stop = owner.other("agent.interrupt_compat:request_hard_interrupt");
            let agent = Object::argument("agent");
            match cause {
                // The agent must not take this stop for one of a person.
                Some(Tuple {
                    items: (of, reason),
                }) if of == generation => {
                    let named = json!({"tool_reason": SHUTDOWN});
                    stop.call_named::<Value>("", (agent, reason), named).await
                }
                _ => stop.call("", [agent]).await,
            }
        }
    ),
    turn!(
        "gateway.run_runtime:_stop_managed_worker",
        |call, reason: Value| async {
            let worker = Live::argument(call, "worker");
            if is_stopped(&worker).await? || worker.is_on("handed_off").await? {
                return Ok(0);
            }
            worker.set("stop_cause", reason).await?;
            let stop = [json!({"type": "stop"})];
            if let Err(error) = worker.call::<Value>("control", stop).await {
                if !is_a(&worker, &error, &[REFUSAL]).await? {
                    return Err(error);
                }
                // The queue of the worker is full, or the worker is gone. It sees the stop in another way.
                let why = error.text();
                tracing::debug!("managed Stop not queued ({why})");
            }
            Ok(1)
        }
    ),
    turn!(
        "gateway.run_runtime:_stop_spawning_managed",
        |call, reason: Value| async {
            let owner = Live::argument(call, "authority");
            let workers = owner.given("workers");
            let starting: Option<Value> = owner.known_field("_managed_spawning").await?;
            let mut count = 0;
            for (session, generation) in Dictionary::or_empty(starting.as_ref()).0 {
                if workers.says("__contains__", [&session]).await? {
                    continue;
                }
                let reason = Some(&reason).filter(|reason| is_true(reason));
                latch(&owner, &session, &generation, reason).await?;
                count += 1;
            }
            Ok(count)
        }
    ),
    turn!(
        "gateway.run_runtime:stop_managed_turns",
        |call, reason: Value| async {
            let run = Live::argument(call, "runner");
            let mut count = 0;
            for owner in owners(&run).await? {
                owner.set("_stop_hands_off", true).await?;
                let stop = own(&run, "stop_authority_turns");
                let named = json!({"reason": reason});
                count += stop.call_named::<i64>("", [owner], named).await?;
            }
            Ok(count)
        }
    ),
    turn!(
        "gateway.run_runtime:interrupt_side_agents",
        |call, reason: Value| async {
            let run = Live::argument(call, "runner");
            let stop = "gateway.session_runtime_workers:interrupt_side_agents";
            run.function::<Value>(stop, (&run, reason)).await
        }
    ),
];

/// Remembers the stop for a turn whose agent does not exist yet. A person who stopped the turn first keeps the last
/// word, so then the reason stays away.
async fn latch(
    owner: &Live<'_>,
    session: &Value,
    generation: &Value,
    reason: Option<&Value>,
) -> Done<()> {
    if let Some(reason) = reason {
        let known: Value = owner.call("pending_stops.get", [session]).await?;
        if known != *generation {
            let name = "pending_stop_causes";
            if owner.child(name).await?.is_none() {
                owner.set(name, json!({})).await?;
            }
            let items = (generation, reason);
            owner.put(name, session, Tuple { items }).await?;
        }
    }
    owner.put("pending_stops", session, generation).await
}

/// Whether the worker ended, or somebody already told it to stop.
async fn is_stopped(worker: &Live<'_>) -> Done<bool> {
    if worker.says("closed.is_set", ()).await? {
        return Ok(true);
    }
    match worker.child("stop").await? {
        Some(stop) => stop.says("is_set", ()).await,
        None => Ok(false),
    }
}

/// The rows of a dictionary in a field, with the values as objects.
async fn pairs<'a>(of: &Live<'a>, path: &str) -> Done<Vec<(Value, Live<'a>)>> {
    let Some(all) = of.child(path).await? else {
        return Ok(Vec::new());
    };
    let mut pairs = Vec::new();
    for row in all.part_of("items", ()).await?.items().await? {
        pairs.push((row.value(0).await?, must(row.item(1).await?)?));
    }
    Ok(pairs)
}

async fn stop_workers(owner: &Live<'_>, goes_on: bool, reason: &Value) -> Done<i64> {
    let stop = own(owner, "_stop_managed_worker");
    let mut count = 0;
    for (session, worker) in pairs(owner, "_managed_workers").await? {
        if is_stopped(&worker).await? {
            continue;
        }
        if !goes_on || !worker.is_on("detachable").await? {
            count += stop.call::<i64>("", (&worker, reason)).await?;
            continue;
        }
        if !worker.is_on("handed_off").await? {
            if let Some(live) = owner.make("sessions.get", [session]).await? {
                let generation: Value = live.call(GENERATION, ["execution_generation"]).await?;
                live.set("handed_off_generation", generation).await?;
            }
            tell(&worker, "hand_off", ()).await?;
        }
        count += 1;
    }
    let workers = match owner.child("_managed_workers").await? {
        Some(workers) => json!(workers),
        None => json!({}),
    };
    let starting = own(owner, "_stop_spawning_managed");
    count += starting.call::<i64>("", (owner, workers, reason)).await?;
    if goes_on {
        // A worker that comes back in this moment goes on for the next gateway too.
        for session in known_items(owner, "_managed_reattaching").await? {
            owner.put("_managed_reattaching", session, true).await?;
            count += 1;
        }
    }
    Ok(count)
}

/// Whether a dictionary in a field has this key.
async fn has(owner: &Live<'_>, name: &str, key: &Value) -> Done<bool> {
    match owner.child(name).await? {
        Some(all) => all.says("__contains__", [key]).await,
        None => Ok(false),
    }
}

/// Stops the agents that work in this program.
async fn stop_agents(owner: &Live<'_>, reason: &Value) -> Done<i64> {
    // A stop must not load new code: the files of the program can already be those of a new release.
    let managed = owner.other("sys:modules");
    let managed = managed.make("get", ["gateway.session_managed_worker"]);
    let managed = managed.await?;
    let running = owner.child("runner._running_agents").await?;
    let mut count = 0;
    for (session, live) in pairs(owner, "sessions").await? {
        let generation: Value = live.call(GENERATION, ["execution_generation"]).await?;
        if generation.is_null()
            || has(owner, "_managed_workers", &session).await?
            || has(owner, "_managed_reattaching", &session).await?
            || has(owner, "_managed_spawning", &session).await?
            || live.known_field("handed_off_generation").await? == Some(generation.clone())
        {
            continue;
        }
        let adopted = owner.make("adopted.get", [&session]).await?;
        let mut agent = None;
        let mut is_adopted = false;
        if let Some(adopted) = adopted {
            is_adopted = adopted.value::<Value>(0).await? == generation;
            if is_adopted {
                agent = adopted.item(1).await?;
            }
        }
        if !is_adopted && let Some(running) = &running {
            let route: Value = live.field("route").await?;
            agent = running.make("get", [route]).await?;
        }
        if let Some(waiting) = &agent
            && waiting.same(&owner.other(WAITS)).await?
        {
            agent = None;
        }
        count += 1;
        let Some(agent) = agent else {
            let latch = own(owner, "_latch_shutdown_stop");
            latch.call::<()>("", (owner, &session, generation)).await?;
            continue;
        };
        if let Some(managed) = &managed {
            let class = managed.child("ManagedWorker").await?;
            let is_worker: bool = agent
                .function("builtins:isinstance", (&agent, class))
                .await?;
            if is_worker {
                let stop = own(owner, "_stop_managed_worker");
                stop.call::<Value>("", (agent, reason)).await?;
                continue;
            }
        }
        let stop = owner.other("gateway.session_runtime_workers:interrupt_for_stop");
        let named = json!({"tool_reason": SHUTDOWN});
        stop.call_named::<Value>("", (owner, agent, STOPPING), named)
            .await?;
    }
    Ok(count)
}
