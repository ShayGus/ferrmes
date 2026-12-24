//! The threads that end a gateway that hangs. An event loop that does not go on cannot end itself, and the service of the
//! computer only starts a gateway again that has ended. It is a part of `gateway/shutdown_watchdog.py` of Hermes.
//!
//! One thread asks the event loop for a sign of life all the time. Another one works while the gateway stops. Both write
//! down what each thread did before they end the program.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{heartbeat::at_least, ledger::process_home, objects::module};
use crate::{
    access::settings::as_float,
    commands::step::{Step, except, is_a, log_error},
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::Object,
    },
};

const MODULE: &str = "gateway.shutdown_watchdog";
const WATCH: &str = "gateway.shutdown_watchdog:start_loop_liveness_watchdog.<locals>._watchdog";
const LOOK: &str = "gateway.shutdown_watchdog:_run_liveness_forensics.<locals>.work";
const STOP: &str = "gateway.shutdown_watchdog:arm_shutdown_watchdog.<locals>._watchdog";
const SAMPLE: &str = "gateway.shutdown_watchdog:_sample_fire_memory.<locals>.<lambda>";
/// The thread looks this often whether somebody stops it, in seconds.
const STEP: f64 = 0.05;
const LONG_STEP: f64 = 1.0;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.shutdown_watchdog:_process_hermes_home",
        |call| async { process_home(&Live::name(call, "builtins:str"), MODULE).await }
    ),
    flow!("gateway.shutdown_watchdog:_home", |call| async {
        match Live::optional(call, "home") {
            Some(home) => Ok(home),
            None => {
                own(&Live::name(call, "builtins:str"), "_process_hermes_home")
                    .part_of("", ())
                    .await
            }
        }
    }),
    flow!(
        "gateway.shutdown_watchdog:get_shutdown_watchdog_dump_path",
        |call| async {
            let near = Live::argument(call, "home");
            let home = own(&near, "_home").part_of("", [&near]).await?;
            home.part_of("joinpath", ("logs", "gateway-shutdown-watchdog.log"))
                .await
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_LoopFloorTimerHandle.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_loop", this.given("loop")).await?;
            this.set("_interval", this.given("interval")).await?;
            this.set("_cancelled", false).await?;
            this.set("_timer", ()).await?;
            this.call::<IgnoredAny>("_tick", ()).await.map(drop)
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_LoopFloorTimerHandle._tick",
        |call| async {
            let this = Live::argument(call, "self");
            if is_true(&this.field("_cancelled").await?) {
                return Ok(());
            }
            let next = (this.part("_interval").await?, this.part("_tick").await?);
            let timer = this.make("_loop.call_later", next).await?;
            this.set("_timer", timer).await
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_LoopFloorTimerHandle.cancel",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_cancelled", true).await?;
            if let Some(timer) = this.child("_timer").await? {
                timer.call::<IgnoredAny>("cancel", ()).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_LoopLivenessWatchdogHandle.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let (stop, thread) = (this.given("stop_event"), this.given("thread"));
            this.set("_stop_event", &stop).await?;
            this.set("stop", stop.part("set").await?).await?;
            this.set("join", thread.part("join").await?).await?;
            this.set("is_alive", thread.part("is_alive").await?).await
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_arm_loop_floor_timer",
        |call, interval: Value| async {
            let near = Live::argument(call, "loop");
            let seconds = as_float(&interval).filter(|seconds| *seconds > 0.0);
            let seconds = match seconds {
                Some(seconds) => json!(seconds),
                None => json!(own(&near, "DEFAULT_LOOP_FLOOR_TIMER_INTERVAL_S")),
            };
            own(&near, "_LoopFloorTimerHandle")
                .part_of("", (&near, seconds))
                .await
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:start_loop_liveness_watchdog",
        |call| async { start(&Live::argument(call, "loop")).await }
    ),
    inner!(
        WATCH,
        |call, probe_timeout: Value, max_strikes: i64| async {
            let most = as_float(&probe_timeout).unwrap_or_default();
            watch(&Live::argument(call, "loop"), most, max_strikes).await
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_run_liveness_forensics",
        |call,
         strikes: Value,
         exit_code: Value,
         probe_interval: Value,
         probe_timeout: Value,
         loop_thread_id: Value| async {
            let stop = Live::argument(call, "stop_event");
            let decided = own(&stop, "threading.Lock").part_of("", ()).await?;
            let state = stop.other("builtins:dict").part_of("", ()).await?;
            let known = json!({
                "stop_event": stop, "decided": decided, "state": state, "strikes": strikes, "exit_code": exit_code,
                "probe_interval": probe_interval, "probe_timeout": probe_timeout, "loop_thread_id": loop_thread_id,
            });
            let work = stop.callback(LOOK, known, &[]).await?;
            let most = own(&stop, "_FIRE_FORENSICS_BUDGET_S");
            own(&stop, "_run_bounded_worker")
                .call::<IgnoredAny>("", (work, "gateway-liveness-forensics", most))
                .await?;
            // The thread above can stand still while it has the lock. Then the program ends too.
            let most = json!({"timeout": own(&stop, "_DECISION_LOCK_S")});
            if !is_true(&decided.call_named("acquire", (), most).await?) {
                return Ok(true);
            }
            let result = async {
                let is_sure = is_true(&state.call("get", ["committed"]).await?);
                Ok(is_sure || !is_set(&stop).await?)
            };
            let result = result.await;
            decided.call::<IgnoredAny>("release", ()).await?;
            result
        }
    ),
    inner!(LOOK, |call,
                  strikes: Value,
                  exit_code: Value,
                  probe_interval: Value,
                  probe_timeout: Value| async {
        let stop = Live::argument(call, "stop_event");
        let text = "Gateway event loop missed %d consecutive liveness probes; dumping all thread stacks and exiting \
                    with code %d so the service supervisor can restart it.";
        let said = own(&stop, "logger")
            .call::<IgnoredAny>("critical", (text, &strikes, &exit_code))
            .await;
        except(said)?.ok();
        let memory: Value = own(&stop, "_sample_fire_memory").call("", ()).await?;
        let mut snapshot = json!({"strikes": strikes, "probe_interval_s": probe_interval});
        if let (Some(snapshot), Some(memory)) = (snapshot.as_object_mut(), memory.as_object()) {
            snapshot.extend(memory.clone());
        }
        let path = own(&stop, "get_shutdown_watchdog_dump_path")
            .part_of("", ())
            .await?;
        let time =
            as_float(&probe_timeout).unwrap_or_default() * as_float(&strikes).unwrap_or_default();
        let about = json!({
            "delay_s": time, "snapshot": snapshot, "event": "loop_liveness_watchdog_fired",
            "loop_thread_id": Object::argument("loop_thread_id"),
        });
        let write = own(&stop, "_write_watchdog_dump");
        write.call_named::<IgnoredAny>("", [path], about).await?;
        let state = Live::argument(call, "state");
        let decided = Live::argument(call, "decided");
        let does_end = async {
            // Until here, somebody can stop it.
            if is_set(&stop).await? {
                return Ok(false);
            }
            state.put("", "committed", true).await?;
            Ok(true)
        };
        if !decided.hold("", does_end).await? {
            return Ok(());
        }
        let about = json!({"host_memory_pressure": memory.get("host_memory_pressure")});
        own(&stop, "_mark_exited_quietly")
            .call_named::<IgnoredAny>("", (exit_code, "loop_liveness_watchdog"), about)
            .await?;
        let drain = own(&stop, "_drain_log_queue_quietly");
        drain.call::<IgnoredAny>("", ()).await.map(drop)
    }),
    flow!(
        "gateway.shutdown_watchdog:_sample_fire_memory",
        |call| async {
            let near = Live::name(call, "builtins:dict");
            let found = near.part_of("", ()).await?;
            let work = near.callback(SAMPLE, json!({"out": found}), &[]).await?;
            let most = own(&near, "_FIRE_SAMPLE_BUDGET_S");
            own(&near, "_run_bounded_worker")
                .call::<IgnoredAny>("", (work, "gateway-liveness-memory-sample", most))
                .await?;
            let snapshot = found.make("get", ["snapshot"]).await?;
            near.part_of(
                "",
                [json!(snapshot)
                    .as_object()
                    .map_or(json!({}), |_| json!(snapshot))],
            )
            .await
        }
    ),
    inner!(SAMPLE, |call| async {
        let found = Live::argument(call, "out");
        let look = own(&found, "_liveness_memory_snapshot");
        look.call::<IgnoredAny>("", [&found]).await.map(drop)
    }),
    // A computer without free memory can fail to make a thread. Then the caller goes on without it.
    flow!(
        "gateway.shutdown_watchdog:_run_bounded_worker",
        |call| async {
            let target = Live::argument(call, "target");
            let about = json!({"target": target, "daemon": true, "name": target.given("name")});
            let work = async {
                let class = own(&target, "threading.Thread");
                let thread = class.part_of_named("", (), about).await?;
                thread.call::<IgnoredAny>("start", ()).await?;
                thread
                    .call::<IgnoredAny>("join", [target.given("timeout")])
                    .await
            };
            match work.await {
                Err(error)
                    if !is_a(
                        &target,
                        &error,
                        &["builtins:MemoryError", "builtins:RuntimeError"],
                    )
                    .await? =>
                {
                    Err(error)
                }
                _ => Ok(()),
            }
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_liveness_memory_snapshot",
        |call| async {
            let found = Live::argument(call, "out");
            if let Err(error) = except(note_memory(&found).await)? {
                let text = "Fire-time memory snapshot failed";
                except(log_error(&found, MODULE, "debug", text, &error).await)?.ok();
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_drain_log_queue_quietly",
        |call| async {
            let near = Live::name(call, "hermes_logging:drain_log_queue");
            let most = json!({"timeout": own(&near, "_LOG_DRAIN_S")});
            except(near.call_named::<IgnoredAny>("", (), most).await)?.ok();
            Ok::<_, crate::rules::HermesError>(())
        }
    ),
    flow!("gateway.shutdown_watchdog:_hard_exit", |call| async {
        let near = Live::argument(call, "exit_code");
        // The programs of the agent would live on. A module that Python did not load yet has none.
        let programs = own(&near, "sys.modules");
        let programs = programs
            .make("get", ["terminal_backends.environment_foreground"])
            .await?;
        if let Some(programs) = programs {
            let end = programs.call_named::<IgnoredAny>(
                "kill_live_foreground_processes",
                (),
                json!({"now": true}),
            );
            except(end.await)?.ok();
        }
        own(&near, "os._exit")
            .call::<IgnoredAny>("", [&near])
            .await
            .map(drop)
    }),
    flow!(
        "gateway.shutdown_watchdog:_mark_exited_quietly",
        |call, exit_code: Value, reason: Value, host_memory_pressure: Value| async {
            let near = Live::argument(call, "exit_code");
            let about = json!({"reason": reason, "host_memory_pressure": host_memory_pressure});
            let mark = near.other("gateway.lifecycle_ledger:mark_exited");
            except(mark.call_named::<IgnoredAny>("", [&near], about).await)?.ok();
            let stamp = near.other("hermes_cli.observability.shared_metrics_process:stamp_exit");
            except(stamp.call::<IgnoredAny>("", ["watchdog"]).await)?.ok();
            // Other parts of the gateway write this file too, so it is the last step.
            let again: Value = own(&near, "GATEWAY_SERVICE_RESTART_EXIT_CODE")
                .field("")
                .await?;
            let mut state =
                json!({"gateway_state": "degraded", "exit_reason": reason, "wait_timeout": 0.25});
            if exit_code == again {
                state["restart_requested"] = true.into();
            }
            let write = near.other("gateway.status:write_runtime_status");
            except(write.call_named::<IgnoredAny>("", (), state).await)?.ok();
            Ok::<_, crate::rules::HermesError>(())
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:arm_shutdown_watchdog",
        |call, delay_s: Value, exit_code: Value| async {
            let near = Live::name(call, "builtins:str");
            let done = match Live::optional(call, "done_event") {
                Some(done) => done,
                None => own(&near, "threading.Event").part_of("", ()).await?,
            };
            let usual: Value = own(&near, "DEFAULT_SHUTDOWN_WATCHDOG_GRACE_S")
                .field("")
                .await?;
            let delay = as_float(&at_least(&delay_s, &usual, 0.0)).unwrap_or_default();
            if delay <= 0.0 {
                return Ok(done);
            }
            let known = json!({
                "done": done, "delay": delay, "exit_code": exit_code, "snapshot_fn": near.given("snapshot_fn"),
                "dump_path": near.given("dump_path"),
            });
            let target = near.callback(STOP, known, &[]).await?;
            let about = json!({"target": target, "daemon": true, "name": near.given("name")});
            let begin = async {
                let thread = own(&near, "threading.Thread")
                    .part_of_named("", (), about)
                    .await?;
                thread.call::<IgnoredAny>("start", ()).await
            };
            if let Err(error) = except(begin.await)? {
                log_error(
                    &near,
                    MODULE,
                    "debug",
                    "Failed to arm shutdown watchdog",
                    &error,
                )
                .await?;
            }
            Ok(done)
        }
    ),
    inner!(STOP, |call, delay: f64| async {
        let done = Live::argument(call, "done");
        let end = time(&done).await? + delay;
        loop {
            let rest = end - time(&done).await?;
            if rest <= 0.0 {
                break;
            }
            if waits(&done, rest.min(LONG_STEP)).await? {
                return Ok(());
            }
        }
        if is_set(&done).await? {
            return Ok(());
        }
        end_a_long_stop(&done, delay).await
    }),
    flow!(
        "gateway.shutdown_watchdog:disarm_after_teardown",
        |call| async {
            let done = Live::argument(call, "done_event");
            if let Some(owner) = Live::optional(call, "owner") {
                owner.set("_stop_guard_entered", true).await?;
            }
            let Err(error) = call.give::<IgnoredAny>(Value::Null).await else {
                return done.call::<IgnoredAny>("set", ()).await.map(drop);
            };
            if !is_a(&done, &error, &["builtins:Exception"]).await? {
                let text = "Gateway stop interrupted (%s); the shutdown watchdog stays armed to force the exit";
                let said = own(&done, "logger");
                said.call::<IgnoredAny>("warning", (text, error.class_name()))
                    .await?;
                return Err(error);
            }
            let has_begun = match Live::optional(call, "shutdown_event") {
                Some(shutdown) => is_set(&shutdown).await?,
                None => false,
            };
            if has_begun {
                let text =
                    "Gateway stop failed after the shutdown began; the shutdown tail still runs";
                log_error(&done, MODULE, "error", text, &error).await?;
                done.call::<IgnoredAny>("set", ()).await?;
            } else {
                let text =
                    "Gateway stop failed; the shutdown watchdog stays armed to force the exit";
                log_error(&done, MODULE, "error", text, &error).await?;
            }
            Err(error)
        }
    ),
];

/// A name of the module.
pub(super) fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

/// `time.monotonic()`.
async fn time(near: &Live<'_>) -> Step<f64> {
    own(near, "time.monotonic").call("", ()).await
}

async fn is_set(event: &Live<'_>) -> Step<bool> {
    Ok(is_true(&event.call("is_set", ()).await?))
}

/// Waits until somebody sets the event, and says whether somebody did.
async fn waits(event: &Live<'_>, seconds: impl serde::Serialize) -> Step<bool> {
    let most = json!({"timeout": seconds});
    Ok(is_true(&event.call_named("wait", (), most).await?))
}

async fn start<'a>(events: &Live<'a>) -> Step<Option<Live<'a>>> {
    let stop = own(events, "threading.Event").part_of("", ()).await?;
    // The first thing that a person wants to see later is what the thread of the event loop did. This runs in it.
    let thread: Option<Value> = events.known_field("_thread_id").await?;
    let thread = match thread.filter(Value::is_i64) {
        Some(thread) => thread,
        None => own(events, "threading.get_ident").call("", ()).await?,
    };
    let given = |name: &str| events.given(name);
    let known = json!({
        "loop": events, "stop_event": stop, "loop_thread_id": thread, "probe_interval": given("probe_interval"),
        "probe_timeout": given("probe_timeout"), "max_strikes": given("max_strikes"), "exit_code": given("exit_code"),
    });
    let target = events.callback(WATCH, known, &[]).await?;
    let about = json!({"target": target, "daemon": true, "name": "gateway-loop-liveness-watchdog"});
    let thread = own(events, "threading.Thread")
        .part_of_named("", (), about)
        .await?;
    if let Err(error) = except(thread.call::<IgnoredAny>("start", ()).await)? {
        let text = "Failed to start gateway loop liveness watchdog";
        log_error(events, MODULE, "debug", text, &error).await?;
        return Ok(None);
    }
    let handle = own(events, "_LoopLivenessWatchdogHandle");
    handle.part_of("", (stop, thread)).await.map(Some)
}

/// Asks the event loop for a sign of life again and again. After some questions without an answer, it ends the program.
/// Somebody can stop it before each step.
async fn watch(events: &Live<'_>, most: f64, max_strikes: i64) -> Step<()> {
    let stop = events.given("stop_event");
    let mut strikes = 0;
    while !waits(&stop, events.given("probe_interval")).await? {
        let answer = own(events, "threading.Event").part_of("", ()).await?;
        let ask = events.call::<IgnoredAny>("call_soon_threadsafe", [answer.part("set").await?]);
        if let Err(error) = except(ask.await)? {
            // A closed event loop needs no guard.
            if !is_a(events, &error, &["builtins:RuntimeError"]).await? {
                let text = "Failed to schedule gateway loop liveness probe";
                log_error(events, MODULE, "debug", text, &error).await?;
            }
            return Ok(());
        }
        let end = time(events).await? + most;
        loop {
            if is_set(&stop).await? {
                return Ok(());
            }
            let rest = end - time(events).await?;
            if rest <= 0.0 || waits(&answer, rest.min(STEP)).await? {
                break;
            }
        }
        if is_set(&answer).await? {
            strikes = 0;
            continue;
        }
        if is_set(&stop).await? {
            return Ok(());
        }
        strikes += 1;
        if strikes < max_strikes {
            continue;
        }
        if is_set(&stop).await? {
            return Ok(());
        }
        let given = |name: &str| events.given(name);
        let about = json!({
            "strikes": strikes, "exit_code": given("exit_code"), "probe_interval": given("probe_interval"),
            "probe_timeout": given("probe_timeout"), "loop_thread_id": given("loop_thread_id"),
        });
        let look = own(events, "_run_liveness_forensics");
        if is_true(&look.call_named("", [&stop], about).await?) {
            let exit = own(events, "_hard_exit");
            exit.call::<IgnoredAny>("", [given("exit_code")]).await?;
        }
    }
    Ok(())
}

/// The memory of the computer now. A gateway that hangs did not write it down for some time.
async fn note_memory(found: &Live<'_>) -> Step<()> {
    let memory: Value = own(found, "sample_memory").call("", ()).await?;
    let stalls: Value = own(found, "sample_pressure_stall").call("", ()).await?;
    let known = |name: &str| memory.get(name).cloned().unwrap_or_default();
    let sizes = (known("mem_available_kib"), known("mem_total_kib"));
    let pressure: Value = own(found, "classify_pressure").call("", sizes).await?;
    let snapshot = json!({"mem": memory, "psi": stalls, "host_memory_pressure": pressure});
    found.put("", "snapshot", snapshot).await?;
    let worst: Value = own(found, "PRESSURE_CRITICAL").field("").await?;
    if pressure != worst {
        return Ok(());
    }
    let unknown = || json!("n/a");
    let mut parts = vec![json!(
        "Host memory pressure is critical at the liveness-watchdog kill (MemAvailable %s MiB of %s MiB, gateway RSS %s \
         MiB, PSI memory full avg10=%s): a restart frees only the gateway's own memory; if other processes hold the \
         rest, the next gateway will be starved the same way."
    )];
    for name in ["mem_available_kib", "mem_total_kib", "rss_kib"] {
        let size: Value = own(found, "_mb").call("", [known(name)]).await?;
        parts.push(if size.is_null() { unknown() } else { size });
    }
    let stall = stalls.pointer("/memory/full_avg10");
    parts.push(stall.cloned().unwrap_or_else(unknown));
    own(found, "logger")
        .call::<IgnoredAny>("error", parts)
        .await
        .map(drop)
}

/// The gateway did not stop in time. This writes down what each thread does and ends the program.
async fn end_a_long_stop(done: &Live<'_>, delay: f64) -> Step<()> {
    let snapshot = match done.given("snapshot_fn").child("").await? {
        None => None,
        Some(ask) => Some(match except(ask.make("", ()).await)? {
            Ok(snapshot) => json!(snapshot),
            Err(error) => {
                let text: Value = done.function("builtins:repr", [error]).await?;
                json!({"snapshot_error": text})
            }
        }),
    };
    let path = match done.given("dump_path").child("").await? {
        Some(path) => path,
        None => {
            own(done, "get_shutdown_watchdog_dump_path")
                .part_of("", ())
                .await?
        }
    };
    let about = json!({"delay_s": delay, "snapshot": snapshot});
    let write = own(done, "_write_watchdog_dump");
    write.call_named::<IgnoredAny>("", [&path], about).await?;
    let text = "Shutdown watchdog fired after %.0fs — forcing process exit (asyncio drain path appears wedged; see %s)";
    let said = own(done, "logger").call::<IgnoredAny>("critical", (text, delay, path));
    except(said.await)?.ok();
    for stream in ["sys.stdout", "sys.stderr"] {
        except(own(done, stream).call::<IgnoredAny>("flush", ()).await)?.ok();
    }
    // The next gateway needs these, so they go before the last lines of the log.
    let free = async {
        let status = module(done, "gateway.status").await?;
        status.call::<IgnoredAny>("remove_pid_file", ()).await?;
        status
            .call::<IgnoredAny>("release_gateway_runtime_lock", ())
            .await
    };
    except(free.await)?.ok();
    own(done, "_drain_log_queue_quietly")
        .call::<IgnoredAny>("", ())
        .await?;
    let code = done.given("exit_code");
    own(done, "_mark_exited_quietly")
        .call::<IgnoredAny>("", (&code, "shutdown_watchdog"))
        .await?;
    own(done, "_hard_exit")
        .call::<IgnoredAny>("", [code])
        .await
        .map(drop)
}
