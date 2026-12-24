//! The work that runs now in each profile, and its stop.

use std::path::Path;

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, is_true},
    },
    turn::tools::{attributes, quiet, set_all, sleep, tell},
};

const ALL: &str = "gateway.session_runtime_workers:all_authorities";
const RUNNING: &str = "gateway.session_runtime_workers:executing_sessions";
const PHYSICAL: &str = "gateway.session_runtime_workers:physical_workers";
const UNITS: &str = "gateway.session_runtime_workers:managed_worker_units";
const PROFILE: &str = "gateway.session_runtime_workers:_authority_profile_name";
const PROMPTS: &str = "gateway.session_runtime_workers:_open_prompts";
const SIDE: &str = "gateway.session_runtime_workers:side_agents";
const WRITES: &str = "gateway.session_runtime_workers:mutation_tasks";
const THREADS: &str = "gateway.session_runtime_workers:owner_threads";
const INTERRUPT: &str = "gateway.session_runtime_workers:interrupt_for_stop";
const COUNT: &str = "gateway.session_runtime_workers:persist_work_count";
const CLOSE: &str = "gateway.session_runtime_workers:persist_work_count.<locals>.close_window";
const STOP: &str = "gateway.session_runtime_workers:stop_authority_work";
const STOPPING: &str = "gateway shutdown";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_runtime_workers:uncounted_runtime_work",
        |call| async { count(&Live::argument(call, "runner")).await }
    )
    .keeps(KEPT),
    flow!(PROFILE, |call| async {
        let owner = Live::argument(call, "authority");
        profile_of(&owner.given("runner"), &owner).await
    })
    .keeps(KEPT),
    flow!(UNITS, |call, profile: Value| async {
        let owner = Live::argument(call, "authority");
        units_of(&owner, &profile).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:wedged_managed_turn_count",
        |call, timeout: f64| async {
            let run = Live::argument(call, "runner");
            let now: f64 = run.function("time:monotonic", ()).await?;
            let mut count = 0;
            for owner in all(&run).await? {
                for (chat, worker) in open_workers(&owner).await? {
                    let [last] = attributes(&worker, ["last_frame_at"]).await?;
                    let is_quiet = now - last.as_f64().unwrap_or(now) >= timeout;
                    // A person can answer an open question at any time, so this worker is not stuck.
                    if is_quiet && !owner.other(PROMPTS).says("", (&owner, chat)).await? {
                        count += 1;
                    }
                }
            }
            Ok(count)
        }
    )
    .keeps(KEPT),
    flow!(PROMPTS, |call, sid: Value| async {
        let owner = Live::argument(call, "authority");
        match chat_of(&owner, &sid).await? {
            Some(live) => live.is_on("controls.remote_responders").await,
            None => Ok(false),
        }
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:annotate_waiting_prompts",
        |call| async {
            let units = Live::argument(call, "units");
            if units.is_true().await? {
                mark(&Live::argument(call, "runner"), &units).await?;
            }
            Ok(units)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:uncounted_runtime_work_units",
        |call| async {
            let pid: Value = call.get("$HERE").unwrap_or_default();
            all_units(&Live::argument(call, "runner"), &pid).await
        }
    )
    .keeps(KEPT),
    flow!(SIDE, |call| async {
        let owner = Live::argument(call, "authority");
        let mut open = Vec::new();
        let Some(all) = owner.child("_side_agents").await? else {
            return Ok(open);
        };
        let is_gone = owner.other("gateway.session_tui_side:_abandoned");
        for row in all.part_of("items", ()).await?.items().await? {
            if !is_gone.says("", [row.item(1).await?]).await? {
                open.push(row);
            }
        }
        Ok(open)
    })
    .keeps(KEPT),
    flow!(
        INTERRUPT,
        |call, message: Value, tool_reason: Value| async {
            let (owner, agent) = (
                Live::argument(call, "authority"),
                Live::argument(call, "agent"),
            );
            let stop = owner.other("agent.interrupt_compat:request_hard_interrupt");
            let named = json!({"tool_reason": tool_reason});
            let done = stop.make_named("", (&agent, message), named).await;
            if let Ok(done) = except(done)? {
                return Ok(json!(done));
            }
            // The stop goes on for all others. The log gets one line for each agent.
            if owner.child("_stop_interrupt_failures").await?.is_none() {
                owner.set("_stop_interrupt_failures", json!({})).await?;
            }
            let failed = owner.part("_stop_interrupt_failures").await?;
            let id: Value = agent.function("builtins:id", [&agent]).await?;
            if !failed.says("__contains__", [&id]).await? {
                // The list holds the agent, so no other agent gets its id in this time.
                failed.put("", id, &agent).await?;
                let class: Value = agent.field("__class__.__name__").await?;
                tracing::warn!(
                    "Stop interrupt of {} raised; the stop continues",
                    str_of(&class)
                );
            }
            Ok(json!(false))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:interrupt_side_agents",
        |call, reason: Value| async {
            let run = Live::argument(call, "runner");
            let mut count = 0;
            for owner in all(&run).await? {
                for row in listed(&owner, SIDE).await? {
                    if interrupt(&owner, row.item(1).await?, &reason).await? {
                        count += 1;
                    }
                }
            }
            Ok(count)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:publish_work_count",
        |call| async {
            let owner = Live::argument(call, "authority");
            match owner.child("runner._persist_active_agents").await? {
                Some(write) => write.make("", ()).await.map(drop),
                None => Ok(()),
            }
        }
    )
    .keeps(KEPT),
    flow!(COUNT, |call| async {
        publish(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    inner!(CLOSE, |call| async {
        let owner = Live::argument(call, "authority");
        owner.set("runner._work_count_window", Value::Null).await?;
        let args = ("_work_count_changed", false);
        if owner.says("runner.__dict__.pop", args).await? {
            owner.function::<()>(COUNT, [&owner]).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(WRITES, |call| async {
        let owner = Live::argument(call, "authority");
        let mut lists = Vec::new();
        for name in ["_mutation_tasks", "_bot_mailbox_operations"] {
            lists.extend(owner.child(name).await?);
        }
        let mut open = Vec::new();
        if lists.is_empty() {
            return Ok(open);
        }
        let first = made("builtins:set", &NONE);
        let lists: Vec<_> = [first]
            .into_iter()
            .chain(lists.iter().map(|list| json!(list)))
            .collect();
        let tasks = owner.other("builtins:set.union").part_of("", lists).await?;
        for task in tasks.items().await? {
            if !task.says("done", ()).await? {
                open.push(task);
            }
        }
        Ok(open)
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:track_owner_thread",
        |call| async {
            let owner = Live::argument(call, "authority");
            if owner.child("_owner_threads").await?.is_none() {
                owner.set("_owner_threads", json!([])).await?;
            }
            let mut open = listed(&owner, THREADS).await?;
            open.push(Live::argument(call, "thread"));
            let all = made("builtins:slice", &[Value::Null]);
            owner.put("_owner_threads", all, open).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:untrack_owner_thread",
        |call| async {
            let thread = Live::argument(call, "thread");
            if let Some(all) = Live::argument(call, "authority")
                .child("_owner_threads")
                .await?
                && all.says("__contains__", [&thread]).await?
            {
                tell(&all, "remove", [thread]).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(THREADS, |call| async {
        let owner = Live::argument(call, "authority");
        let mut open = Vec::new();
        if let Some(all) = owner.child("_owner_threads").await? {
            for thread in all.items().await? {
                // A thread that did not start yet counts too.
                if thread.says("is_alive", ()).await? || thread.child("ident").await?.is_none() {
                    open.push(thread);
                }
            }
        }
        Ok(open)
    })
    .keeps(KEPT),
    flow!(STOP, |call| async {
        stop(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_runtime_workers:join_authority_work",
        |call, timeout: f64| async {
            let owner = Live::argument(call, "authority");
            let joined = join(&owner, timeout).await;
            // The list must not hold the agents after this.
            let forget = tell(&owner, "__delattr__", ["_stop_interrupt_failures"]).await;
            match forget {
                Err(error) if !is_a(&owner, &error, &["builtins:AttributeError"]).await? => {
                    joined.and(Err(error))
                }
                _ => joined,
            }
        }
    )
    .keeps(KEPT),
];

async fn all<'a>(run: &Live<'a>) -> Done<Vec<Live<'a>>> {
    run.other(ALL).part_of("", [run]).await?.items().await
}

/// What a function of this file says about an authority, as a list.
async fn listed<'a>(owner: &Live<'a>, find: &str) -> Done<Vec<Live<'a>>> {
    owner.other(find).part_of("", [owner]).await?.items().await
}

async fn chat_of<'a>(owner: &Live<'a>, chat: &Value) -> Done<Option<Live<'a>>> {
    match owner.child("sessions").await? {
        Some(chats) => chats.make("get", [chat]).await,
        None => Ok(None),
    }
}

/// The workers of an authority that still run, with the ids of their chats.
async fn open_workers<'a>(owner: &Live<'a>) -> Done<Vec<(Value, Live<'a>)>> {
    let mut open = Vec::new();
    let Some(all) = owner.child("_managed_workers").await? else {
        return Ok(open);
    };
    for row in all.part_of("items", ()).await?.items().await? {
        let worker = row.part_of("__getitem__", [1]).await?;
        if !worker.says("closed.is_set", ()).await? {
            open.push((row.value(0).await?, worker));
        }
    }
    Ok(open)
}

/// The running chats of an authority that neither the list of the agents nor the list of the workers has.
async fn other_chats(run: &Live<'_>, owner: &Live<'_>) -> Done<Vec<(Value, Value)>> {
    let mut chats = Vec::new();
    for row in listed(owner, RUNNING).await? {
        let chat: Value = row.value(0).await?;
        let route: Value = row
            .part_of("__getitem__", [1])
            .await?
            .field("route")
            .await?;
        let is_known = match run.child("_running_agents").await? {
            Some(agents) => agents.says("__contains__", [&route]).await?,
            None => false,
        };
        let is_managed = match owner.child("_managed_workers").await? {
            Some(workers) => workers.says("__contains__", [&chat]).await?,
            None => false,
        };
        if !is_known && !is_managed {
            chats.push((chat, route));
        }
    }
    Ok(chats)
}

async fn count(run: &Live<'_>) -> Done<usize> {
    let mut count = 0;
    for owner in all(run).await? {
        count += open_workers(&owner).await?.len();
        count += other_chats(run, &owner).await?.len();
        for find in [WRITES, SIDE] {
            count += owner
                .other(find)
                .part_of("", [&owner])
                .await?
                .length()
                .await?;
        }
    }
    Ok(count)
}

/// The name of the profile that an authority serves. The gateway itself can be in another profile than `default`.
async fn profile_of(run: &Live<'_>, owner: &Live<'_>) -> Done<Option<Value>> {
    if let Some(all) = run.child("session_authorities").await?
        && let Some(find) = all.method("profile_name").await?
        && let Some(name) = quiet(find.call::<Value>("", [owner]).await)?.filter(is_true)
    {
        return Ok(Some(name));
    }
    let [profile, home] = attributes(owner, ["profile_id", "home"]).await?;
    let Some(home) = [profile, home].into_iter().find(is_true) else {
        return Ok(None);
    };
    let name = async {
        let home = made("builtins:str", &[home]);
        let find = owner.other("pathlib:Path");
        let home = find
            .part_of("", [home])
            .await?
            .part_of("resolve", ())
            .await?;
        let root = owner.other("hermes_constants:get_default_hermes_root");
        let root = root.part_of_named("", (), json!({"home": home})).await?;
        let root = root.part_of("resolve", ()).await?;
        let home: String = owner.function("builtins:str", [home]).await?;
        let root: String = owner.function("builtins:str", [root]).await?;
        let (home, root) = (Path::new(&home), Path::new(&root));
        if home == root {
            return Ok(Some(Value::from("default")));
        }
        let is_named = home.parent() == Some(&root.join("profiles"));
        let name = home.file_name().filter(|_| is_named);
        Ok(name.map(|name| name.to_string_lossy().into()))
    };
    Ok(quiet(name.await)?.flatten())
}

/// One row for each worker of an authority: its chat and its own program.
async fn units_of(owner: &Live<'_>, profile: &Value) -> Done<Vec<Dictionary>> {
    let mut units = Vec::new();
    for (chat, worker) in open_workers(owner).await? {
        // A small starter program can stand between the gateway and the worker.
        let pid: Value = match worker.child("worker").await? {
            Some(own) if own.is_true().await? => own.value(0).await?,
            _ => worker.field("process.pid").await?,
        };
        let route = match chat_of(owner, &chat).await? {
            Some(live) => attributes(&live, ["route"]).await?,
            None => [Value::Null],
        };
        let mut unit = Dictionary::default();
        unit.put("kind", "managed");
        unit.put("session", chat);
        unit.put("pid", pid);
        if is_true(profile) {
            unit.put("profile", profile.clone());
        }
        if is_true(&route[0]) {
            unit.put("route", route[0].clone());
        }
        units.push(unit);
    }
    Ok(units)
}

async fn all_units(run: &Live<'_>, pid: &Value) -> Done<Vec<Dictionary>> {
    let mut units: Vec<Dictionary> = Vec::new();
    for owner in all(run).await? {
        let profile: Value = run.function(PROFILE, (run, &owner)).await?;
        let named = json!({"profile": profile});
        let own: Vec<Dictionary> = owner.other(UNITS).call_named("", [&owner], named).await?;
        units.extend(own);
        let mut add = |kind: &str, rows: &[(&str, Value)]| {
            let mut unit = Dictionary::default();
            unit.put("kind", kind);
            for (key, value) in rows {
                unit.put(key, value.clone());
            }
            unit.put("pid", pid.clone());
            if is_true(&profile) {
                unit.put("profile", profile.clone());
            }
            units.push(unit);
        };
        for (chat, route) in other_chats(run, &owner).await? {
            add("session", &[("session", chat), ("route", route)]);
        }
        for task in listed(&owner, WRITES).await? {
            add("mutation", &[("task", task.call("get_name", ()).await?)]);
        }
        for row in listed(&owner, SIDE).await? {
            let thread = row.part_of("__getitem__", [0]).await?;
            add("side_agent", &[("thread", thread.field("name").await?)]);
        }
    }
    Ok(units)
}

/// Marks the rows of the chats that wait for an answer of a person.
async fn mark(run: &Live<'_>, units: &Live<'_>) -> Done<()> {
    let owners = match all(run).await {
        Err(error) if is_a(run, &error, &["builtins:TypeError"]).await? => Vec::new(),
        owners => owners?,
    };
    let mut waiting = Vec::new();
    for owner in owners {
        let Some(chats) = owner.child("sessions").await? else {
            continue;
        };
        for row in chats.part_of("items", ()).await?.items().await? {
            let live = row.part_of("__getitem__", [1]).await?;
            if let Some(controls) = live.child("controls").await?
                && let Some(kinds) = controls.method("waiting_kinds").await?
                && kinds.says("", ()).await?
            {
                waiting.push(row.value::<Value>(0).await?);
                let [route] = attributes(&live, ["route"]).await?;
                waiting.extend(Some(route).filter(is_true));
            }
        }
    }
    if waiting.is_empty() {
        return Ok(());
    }
    let rows: Vec<Value> = units.function("builtins:list", [units]).await?;
    for (place, row) in rows.iter().enumerate() {
        let Some(row) = Dictionary::of(row) else {
            continue;
        };
        let kind = row.value("kind");
        let is_chat = ["chat", "managed", "session"]
            .iter()
            .any(|name| kind == *name);
        let is_waiting = |key| waiting.contains(&row.value(key));
        if is_chat && (is_waiting("session") || is_waiting("route")) {
            let unit = units.part_of("__getitem__", [place]).await?;
            unit.put("", "waiting_for_user", true).await?;
        }
    }
    Ok(())
}

/// Stops the agent in a holder. A holder is a list with one place, and it can be empty.
async fn interrupt(owner: &Live<'_>, holder: Option<Live<'_>>, reason: &Value) -> Done<bool> {
    let agent = match holder {
        Some(holder) if holder.is_true().await? => holder.item(0).await?,
        _ => None,
    };
    let Some(agent) = agent else {
        return Ok(false);
    };
    let named = json!({"tool_reason": STOPPING});
    let stop = owner.other(INTERRUPT);
    let done: Value = stop.call_named("", (owner, agent, reason), named).await?;
    Ok(is_true(&done))
}

/// Writes the number of running turns into the file of the state. After the start of a gateway many small works end
/// at the same time, so in a short time only the first and the last one write.
async fn publish(owner: &Live<'_>) -> Done<()> {
    let Some(write) = owner.child("runner._persist_active_agents").await? else {
        return Ok(());
    };
    let loop_now = owner
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await;
    let loop_now = match loop_now {
        Err(error) if is_a(owner, &error, &["builtins:RuntimeError"]).await? => {
            return write.make("", ()).await.map(drop);
        }
        found => found?,
    };
    if let Some(open) = owner.child("runner._work_count_window").await?
        && open.same(&loop_now).await?
    {
        return owner.set("runner._work_count_changed", true).await;
    }
    write.make("", ()).await?;
    let close = owner
        .callback(CLOSE, json!({"authority": owner}), &[])
        .await?;
    owner.set("runner._work_count_window", &loop_now).await?;
    let wait = Object::name("gateway.session_runtime_workers:WORK_COUNT_PUBLISH_S");
    loop_now.make("call_later", (wait, close)).await.map(drop)
}

async fn stop(owner: &Live<'_>) -> Done<()> {
    owner.set("_stopping", true).await?;
    if let Some(chats) = owner.child("sessions").await? {
        for live in chats.part_of("values", ()).await?.items().await? {
            let quiet_down = async {
                if let Some(timer) = live.child("pending_retry_timer").await? {
                    timer.make("cancel", ()).await?;
                }
                let marks = [
                    ("pending_retry_timer", Value::Null),
                    ("pending_retry_scheduled", false.into()),
                    ("pending_retry_dirty", false.into()),
                    ("pending_retry_pending", false.into()),
                    ("pending_retry_local_info", false.into()),
                ];
                set_all(&live, &marks).await
            };
            if live.child("event_stream.lock").await?.is_some() {
                live.hold("event_stream.lock", quiet_down).await?;
            } else {
                quiet_down.await?;
            }
        }
    }
    // A worker can appear while the gateway waits, so each look stops all of them again.
    let turns = owner.other("gateway.run_runtime:stop_authority_turns");
    turns
        .make_named("", [owner], json!({"in_process": true}))
        .await?;
    let reason = "Profile runtime is stopping".into();
    for find in [PHYSICAL, SIDE] {
        for row in listed(owner, find).await? {
            interrupt(owner, row.item(1).await?, &reason).await?;
        }
    }
    if let Some(jobs) = owner.child("_cron_cancellations").await? {
        for job in jobs.part_of("values", ()).await?.items().await? {
            job.make("set", ()).await?;
        }
    }
    Ok(())
}

async fn join(owner: &Live<'_>, timeout: f64) -> Done<()> {
    let clock = owner
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let end = clock.call::<f64>("time", ()).await? + timeout;
    loop {
        owner.function::<()>(STOP, [owner]).await?;
        if !is_busy(owner).await? {
            return Ok(());
        }
        if clock.call::<f64>("time", ()).await? >= end {
            let text = "Profile workers did not stop; ownership retained";
            return Err(crate::gateway::rules::HermesError::new(
                "builtins:TimeoutError",
                text,
            ));
        }
        sleep(owner, 0.05).await?;
    }
}

async fn is_busy(owner: &Live<'_>) -> Done<bool> {
    if let Some(tasks) = owner.child("_pending_retry_tasks").await? {
        for task in tasks.items().await? {
            if !task.says("done", ()).await? {
                return Ok(true);
            }
        }
    }
    for find in [PHYSICAL, RUNNING, WRITES, SIDE, THREADS] {
        if !listed(owner, find).await?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}
