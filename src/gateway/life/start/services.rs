//! The parts that the gateway starts beside the chat apps: the guards of the event loop, the worker for the rooms, the
//! sign of life, and a file for the state of all threads after a crash.

use std::{fs, path::PathBuf};

use serde_json::{Value, json};

use super::{CREATE_TASK, SLEEP, TO_THREAD, method, objects::is_on, quiet};
use crate::gateway::{
    commands::step::Step,
    life::homes::AnyPath,
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const ROOMS: &str = "tui_gateway.methods_groups";
const BEAT: &str = "_loop_heartbeat_task";
const DUMP: &str = "gateway.run_startup:faulthandler";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_startup:GatewayStartupMixin._start_hosted_room_worker_sync",
        |call| async {
            let near = Live::name(call, TO_THREAD);
            // This module makes the parts that the rooms need.
            near.function::<Value>("importlib:import_module", ["tui_gateway.server"])
                .await?;
            let find = format!("{ROOMS}:get_hosted_room_service");
            let mut service = near.made_by(&find, ()).await?;
            if service.is_none() {
                let start = format!("{ROOMS}:start_hosted_room_service");
                service = near.made_by(&start, ()).await?;
            }
            let error = |text| HermesError::new("builtins:RuntimeError", text);
            let service =
                service.ok_or_else(|| error("Group Chat worker has no bound session backend"))?;
            let state: Value = service.call("runtime.status", ()).await?;
            let is_so = |name| state.get(name).is_some_and(is_true);
            if !is_so("running") || is_so("stopping") {
                return Err(error("Group Chat worker did not start"));
            }
            Ok::<_, HermesError>(service)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._ensure_hosted_room_worker",
        |runner| async {
            if runner.child("session_authority").await?.is_some() {
                let ensure = "gateway.session_hosted_service:ensure_hosted_service";
                return runner.made_by(ensure, [runner]).await;
            }
            let start = runner.part("_start_hosted_room_worker_sync").await?;
            runner.made_by(TO_THREAD, [start]).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._hosted_room_worker_watcher",
        |runner, interval: Value| async {
            while is_on(runner, "_running").await? {
                runner.make("_ensure_hosted_room_worker", ()).await?;
                runner.function::<Value>(SLEEP, [&interval]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._stop_hosted_room_worker",
        |runner, timeout: Value| async {
            let named = json!({"timeout": timeout});
            if runner.child("session_authority").await?.is_some() {
                let stop = runner.other("gateway.session_hosted_service:stop_hosted_service");
                return stop.call_named::<Value>("", [runner], named).await;
            }
            let stop = runner.other(&format!("{ROOMS}:stop_hosted_room_service"));
            runner.other(TO_THREAD).call_named("", [stop], named).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_loop_heartbeat_task",
        |runner| async {
            let text = "Failed to start gateway loop heartbeat";
            quiet(runner, "debug", text, beat(runner)).await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_loop_liveness_guards",
        |runner| async {
            let start = "gateway.run_startup_liveness:start_loop_liveness_guards";
            let events = runner.given("loop");
            runner.function::<Value>(start, (runner, events)).await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._stop_loop_liveness_guards",
        |runner| async {
            for (field, stop, what) in [
                (
                    "_loop_liveness_watchdog",
                    "stop",
                    "stop gateway loop liveness watchdog",
                ),
                (
                    "_loop_floor_timer_handle",
                    "cancel",
                    "cancel gateway loop floor timer",
                ),
                (BEAT, "cancel", "cancel gateway loop heartbeat task"),
            ] {
                let guard = runner.child(field).await?;
                runner.set(field, Value::Null).await?;
                if let Some(guard) = guard {
                    let text = format!("Failed to {what}");
                    quiet(runner, "debug", &text, guard.call::<Value>(stop, ())).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._open_faulthandler_log",
        |runner| async {
            let folder: Option<AnyPath> = runner.known_field("config.log_dir").await?;
            let folder = match folder {
                Some(AnyPath(folder)) if !folder.as_os_str().is_empty() => folder,
                _ => {
                    let home: AnyPath = runner.function("gateway.run:get_hermes_home", ()).await?;
                    home.0.join("logs")
                }
            };
            open_log(runner, folder).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_install_faulthandler",
        |runner| async {
            let enable = runner.other(&format!("{DUMP}.enable"));
            if let Err(error) = enable.call::<Value>("", ()).await {
                let kinds = [
                    "builtins:RuntimeError",
                    "builtins:ValueError",
                    "builtins:OSError",
                ];
                if !crate::gateway::commands::step::is_a(runner, &error, &kinds).await? {
                    return Err(error);
                }
                // A service can start the gateway without a place for its errors.
                let to_file = async {
                    let file = runner.part_of("_open_faulthandler_log", ()).await?;
                    let named = json!({"file": file, "all_threads": true});
                    enable.call_named::<Value>("", (), named).await
                };
                quiet(
                    runner,
                    "debug",
                    "faulthandler.enable() unavailable",
                    to_file,
                )
                .await?;
            }
            let register = runner.other(DUMP).child("register").await?;
            let signal = runner
                .other("gateway.run_startup:signal")
                .child("SIGUSR2")
                .await?;
            if let (Some(signal), Some(register)) = (signal, register) {
                let work = async {
                    let file = runner.part_of("_open_faulthandler_log", ()).await?;
                    // Without `chain`, or the signal would end the gateway after it wrote the file.
                    let named = json!({"file": file, "all_threads": true, "chain": false});
                    register.call_named::<Value>("", [signal], named).await
                };
                let text = "Could not set up faulthandler file logging";
                quiet(runner, "debug", text, work).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

async fn open_log<'a>(runner: &Live<'a>, folder: PathBuf) -> Step<Option<Live<'a>>> {
    fs::create_dir_all(&folder).map_err(|error| HermesError::os(&error))?;
    let file = folder.join("gateway_faulthandler.log");
    let file = file.display().to_string();
    let how = json!({"encoding": "utf-8"});
    let open = runner.other("builtins:open");
    open.make_named("", (file, "a"), how).await
}

/// Starts the task that writes the sign of life. A loop that hangs writes no more.
async fn beat(runner: &Live<'_>) -> Step<()> {
    if let Some(task) = runner.child(BEAT).await?
        && !task.call::<bool>("done", ()).await?
    {
        return Ok(());
    }
    let start: Option<Value> = runner.known_field("_gateway_started_at").await?;
    let interval = runner.other("gateway.run_startup:DEFAULT_HEARTBEAT_INTERVAL_S");
    let named = json!({"interval_s": interval, "start_time": start.unwrap_or_else(|| 0.0.into())});
    let work = runner
        .other("gateway.run_startup:loop_heartbeat_forever")
        .later_named("", (), named)
        .await?;
    let Some(task) = runner.other(CREATE_TASK).later("", [work]).await? else {
        return Ok(());
    };
    runner.set(BEAT, &task).await?;
    // It runs for ever, so it is no work that keeps the gateway awake.
    task.set("_hermes_supervised_watcher", true).await?;
    if let Some(all) = runner.child("_background_tasks").await? {
        runner.later("_track_task_in", (all, task)).await?;
    }
    Ok(())
}
