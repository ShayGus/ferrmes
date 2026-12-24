//! The writes to the database that a stopping gateway waits for, and the threads of the turns that it still has.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, must},
    automation::tools::kept,
    busy::{NONE, made},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Tuple,
    },
    turn::tools::{CANCELLED, give_this, given, new, tell},
};

macro_rules! workers {
    ($name:literal) => {
        concat!("gateway.session_runtime_workers:", $name)
    };
}

const FINISHED: &str = workers!("track_mutation.<locals>.finished");
const RUN: &str = workers!("tracked_write.<locals>.run");
const LATE: &str = workers!("tracked_write.<locals>.late");
const LOOK: &str = workers!("start_turn_worker.<locals>.<lambda>");
const PHYSICAL: &str = workers!("physical_workers");
/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "authority",
    "operation",
    "tasks",
    "done",
    "write",
    "then",
    "after",
    "refused",
    "runner",
    "hop",
    "order",
    "worker",
    "agent_holder",
    "run_sync",
];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(workers!("executing_sessions"), |call| executing(call)).keeps(KEPT),
    flow!(workers!("track_mutation"), |call| async {
        let owner = Live::argument(call, "authority");
        let tasks = kept(&owner, "_mutation_tasks", made("builtins:set", &NONE)).await?;
        let create = owner.other("asyncio:create_task");
        let task = must(create.later("", [given("operation")]).await?)?;
        tell(&tasks, "add", [&task]).await?;
        let known = json!({"authority": owner, "tasks": tasks});
        let end = owner.callback(FINISHED, known, &["done"]).await?;
        tell(&task, "add_done_callback", [end]).await?;
        Ok(task)
    })
    .keeps(KEPT),
    inner!(FINISHED, |call| async {
        let done = Live::argument(call, "done");
        tell(&Live::argument(call, "tasks"), "discard", [&done]).await?;
        if !done.call::<bool>("cancelled", ()).await? {
            done.make("exception", ()).await?; // the one who waited can be away already
        }
        let count = workers!("persist_work_count");
        done.function::<()>(count, [given("authority")]).await
    })
    .keeps(KEPT),
    flow!(workers!("tracked_write"), |call, ordered: bool| {
        tracked(call, ordered)
    })
    .keeps(KEPT),
    flow!(RUN, |call| async {
        let hop = Live::argument(call, "hop");
        let work = async { hop.make("", [given("write")]).await };
        let result = match Live::optional(call, "order") {
            Some(order) => order.hold("", work).await,
            None => work.await,
        };
        let result = match result {
            Err(error) if !error.is_cancel() => {
                if let Some(refused) = Live::optional(call, "refused") {
                    refused.make("", [&error]).await?;
                }
                return Err(error);
            }
            result => result?,
        };
        match Live::optional(call, "then") {
            None => Ok(result),
            Some(then) => then.make("", [result]).await,
        }
    })
    .keeps(KEPT),
    inner!(LATE, |call| async {
        let done = Live::argument(call, "done");
        if !done.call::<bool>("cancelled", ()).await? && done.make("exception", ()).await?.is_none()
        {
            let result = made(
                "operator:call",
                &[made("builtins:getattr", &(&done, "result"))],
            );
            Live::argument(call, "after").make("", [result]).await?;
        }
        Ok::<_, HermesError>(())
    })
    .keeps(KEPT),
    flow!(workers!("start_turn_worker"), |call| async {
        let runner = Live::argument(call, "runner");
        let worker = Live::argument(call, "worker");
        let track = runner.other(workers!("track_turn_worker"));
        let args = (&runner, &worker, given("agent_holder"));
        let owner = track.make("", args).await?;
        let work = runner.later("_run_in_executor_with_context", [given("run_sync")]);
        let start = runner.other("asyncio:ensure_future");
        let task = must(start.later("", [work.await?]).await?)?;
        worker.set("executor_task", &task).await?;
        if let Some(owner) = owner {
            // The end of a turn gives its agent free. After a cancel the thread can still run, and then it stays.
            let look = owner
                .callback(LOOK, json!({"authority": owner}), &["_"])
                .await?;
            tell(&task, "add_done_callback", [look]).await?;
        }
        Ok::<_, HermesError>(())
    })
    .keeps(KEPT),
    inner!(LOOK, |call| async {
        clean(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(workers!("track_turn_worker"), |call| async {
        let runner = Live::argument(call, "runner");
        let find = runner.other("gateway.session_authorities:active_authority");
        let Some(owner) = find.make("", [&runner]).await? else {
            return Ok(None);
        };
        let workers = kept(&owner, "_turn_workers", json!({})).await?;
        clean(&owner).await?;
        let key = made("builtins:id", &[given("worker")]);
        let pair = Tuple {
            items: (given("worker"), given("agent_holder")),
        };
        workers.put("", key, pair).await?;
        Ok(Some(owner))
    })
    .keeps(KEPT),
    flow!(PHYSICAL, |call| physical(call)).keeps(KEPT),
];

/// Looks at the threads, and forgets those that ended.
async fn clean(owner: &Live<'_>) -> Done<()> {
    let all = owner.other(PHYSICAL).later("", [owner]).await?;
    owner.other("builtins:list").make("", [all]).await.map(drop)
}

/// The chats that have a turn now, with the number of the run.
async fn executing(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let Some(chats) = owner.child("sessions").await? else {
        return Ok(());
    };
    let rows = made(
        "operator:call",
        &[made("builtins:getattr", &(&chats, "items"))],
    );
    let rows = chats.function::<Vec<Tuple<(Value, Value)>>>("builtins:list", [rows]);
    for Tuple { items: (id, _) } in rows.await? {
        let Some(live) = chats.make("get", [&id]).await? else {
            continue;
        };
        let Some(run) = live.child("event_stream.execution").await? else {
            continue;
        };
        let number = "execution_generation";
        let number: Value = run.call("get", [number]).await?;
        let task = live.child("task").await?;
        if let Some(task) = task
            && !number.is_null()
            && !task.call::<bool>("done", ()).await?
        {
            give_this(
                call,
                Tuple {
                    items: (id, live, number),
                },
            )
            .await?;
        }
    }
    Ok(())
}

/// Writes in another thread. The write and what follows it are one task: a caller that goes away does not cut them
/// apart, and a stopping gateway waits for them. Writes with an order keep it.
async fn tracked<'a>(call: &'a Call, ordered: bool) -> Done<Option<Live<'a>>> {
    let owner = Live::argument(call, "authority");
    let mut order = owner.child("_ordered_writes").await?;
    if ordered && order.is_none() {
        let lock = new(&owner, "asyncio:Lock").await?;
        owner.set("_ordered_writes", &lock).await?;
        order = Some(lock);
    }
    let hop = match Live::optional(call, "runner") {
        Some(_) => given("runner"),
        None => json!(owner.other("asyncio:to_thread")),
    };
    let known = json!({
        "hop": hop, "write": given("write"), "then": given("then"), "refused": given("refused"),
        "order": order.filter(|_| ordered),
    });
    let run = must(owner.callback(RUN, known, &[]).await?)?;
    let work = run.later("", ()).await?;
    let track = owner.other(workers!("track_mutation"));
    let task = must(track.later("", (&owner, work)).await?)?;
    let shield = owner.other("asyncio:shield");
    let Some(after) = Live::optional(call, "after") else {
        return shield.make("", [&task]).await;
    };
    match shield.make("", [&task]).await {
        Err(error) if error.is(CANCELLED) => {
            // The write still ends. Then the work after it must run too.
            let late = owner
                .callback(LATE, json!({"after": after}), &["done"])
                .await?;
            tell(&task, "add_done_callback", [late]).await?;
            Err(error)
        }
        result => {
            let result = result?;
            after.make("", [&result]).await?;
            Ok(result)
        }
    }
}

/// The threads that still run a turn, each with its agent.
async fn physical(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let Some(workers) = owner.child("_turn_workers").await? else {
        return Ok(());
    };
    for key in owner
        .function::<Vec<Value>>("builtins:list", [&workers])
        .await?
    {
        let Some(pair) = workers.make("get", [&key]).await? else {
            continue;
        };
        let worker = pair.part_of("__getitem__", [0]).await?;
        if worker.call("worker_done.is_set", ()).await? {
            workers.make("pop", (key, Value::Null)).await?;
        } else {
            give_this(call, pair).await?;
        }
    }
    Ok(())
}
