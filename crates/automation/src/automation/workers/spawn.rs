//! Starts the program of a turn in another thread. A turn that ends during the start leaves no program behind.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, must},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
    turn::tools::{CANCELLED, all_of, each_of, given, in_worker, new, tell},
};

const CREATE: &str = "gateway.session_worker_spawn:acquire_process.<locals>.create";
const LOST: &str = "gateway.session_worker_spawn:acquire_process.<locals>.<lambda>";
const WORKER: &str = "gateway.session_managed_worker:ManagedWorker";
/// These arguments stay in Python.
const KEPT: &[&str] = &["spawn", "args", "kwargs", "lock", "state", "task"];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_worker_spawn:acquire_process",
        |call| async {
            let spawn = Live::argument(call, "spawn");
            let lock = new(&spawn, "threading:Lock").await?;
            let state = json!({"cancelled": false, "process": Value::Null});
            let state = spawn.other("builtins:dict").part_of("", [state]).await?;
            let known = json!({
                "spawn": spawn, "args": given("args"), "kwargs": given("kwargs"), "lock": lock, "state": state,
            });
            let create = spawn.callback(CREATE, known, &[]).await?;
            let work = spawn.other("asyncio:to_thread").later("", [create]).await?;
            let task = must(spawn.other("asyncio:create_task").later("", [work]).await?)?;
            let error = match spawn.other("asyncio:shield").part_of("", [&task]).await {
                Err(error) if error.is(CANCELLED) => error,
                process => {
                    let process = process?;
                    lock.hold("", async { put(&state, "process", Value::Null).await }).await?;
                    return Ok(process);
                }
            };
            let take = async {
                put(&state, "cancelled", true.into()).await?;
                let process = state.make("get", ["process"]).await?;
                put(&state, "process", Value::Null).await?;
                Ok(process)
            };
            if let Some(process) = lock.hold("", take).await? {
                let worker = spawn.other(WORKER).part_of("", [process]).await?;
                in_worker::<()>(&worker, "close", ()).await?;
            }
            // When the start still runs, its thread ends the program.
            let lost = spawn.callback(LOST, json!({}), &["task"]).await?;
            tell(&task, "add_done_callback", [lost]).await?;
            Err::<Live<'_>, _>(error)
        }
    )
    .keeps(KEPT),
    inner!(CREATE, |call| async {
        let args = each_of(&Live::argument(call, "args")).await?;
        let named: Value = all_of(call, "kwargs").await?.into();
        let spawn = Live::argument(call, "spawn");
        let process = spawn.part_of_named("", args, named).await?;
        let state = Live::argument(call, "state");
        let give = async {
            let is_cancelled: bool = state.call("__getitem__", ["cancelled"]).await?;
            if !is_cancelled {
                put(&state, "process", json!(process)).await?;
            }
            Ok(is_cancelled)
        };
        if Live::argument(call, "lock").hold("", give).await? {
            let worker = spawn.other(WORKER).part_of("", [&process]).await?;
            tell(&worker, "close", ()).await?;
        }
        Ok::<_, HermesError>(process)
    })
    .keeps(KEPT),
    inner!(LOST, |call| async {
        let task = Live::argument(call, "task");
        if !task.call::<bool>("cancelled", ()).await? {
            task.make("exception", ()).await?;
        }
        Ok::<_, HermesError>(())
    })
    .keeps(KEPT),
];

async fn put(state: &Live<'_>, key: &str, value: Value) -> Done<()> {
    state.put("", key, value).await
}
