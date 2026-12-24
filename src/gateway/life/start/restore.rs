//! What happens between the connection of the chat apps and the first new message: the old turns go on, and new messages
//! wait. No step can hold the new messages for ever, because each one has a limit.

use serde_json::{Value, json};

use super::{
    CREATE_TASK, DEBUG, ENSURE_FUTURE, PENDING, TO_THREAD, log, method,
    objects::{is_on, text_of, things, wait_for},
    quiet,
};
use crate::gateway::{
    access::settings::float,
    commands::step::{Step, except},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Set, Truth},
    },
};

const REPORT: &str =
    "gateway.run_startup:GatewayStartupMixin._late_failure_callback.<locals>._report";
const BOOT_SENDS: &str =
    "gateway.run_startup:GatewayStartupMixin._await_startup_boot_sends.<locals>._boot_sends";
const TASKS: &str = "_startup_restore_tasks";
const QUEUE: &str = "_startup_restore_queue";
const WARMUP_LIMIT: &str = "gateway.run:_startup_warmup_timeout_secs";
const RESTORE_LIMIT: &str = "gateway.run:_startup_restore_drain_timeout_secs";
const LOOP: &str = "gateway.run_startup:asyncio.get_running_loop";
const MONOTONIC: &str = "gateway.run_startup:time.monotonic";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._run_startup_resume_event",
        |runner, session_key: Value| async {
            let result = resume(runner, &session_key).await;
            // The place of the agent becomes free, also after a cancel.
            free_place(runner, &session_key).await?;
            result
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._queue_startup_restore_event",
        |runner| async {
            let queue = if let Some(queue) = runner.child(QUEUE).await? {
                queue
            } else {
                runner.set(QUEUE, json!([])).await?;
                runner.part(QUEUE).await?
            };
            let event = runner.given("event");
            queue.call::<Value>("append", [&event]).await?;
            let place = async {
                let source = event.child("source").await?;
                let (mut app, mut chat) = (None, None);
                if let Some(source) = source {
                    chat = Some(source.field::<Value>("chat_id").await?);
                    app = source.known_field::<Value>("platform.value").await?;
                }
                let or_unknown = |word: Option<Value>| async {
                    let word = word.unwrap_or_else(|| "unknown".into());
                    text_of(runner, &word).await
                };
                Ok((or_unknown(app).await?, or_unknown(chat).await?))
            };
            if let Ok((app, chat)) = except(place.await)? {
                tracing::info!(
                    "Queued inbound message during gateway startup restore: platform={app} chat={chat}"
                );
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._drain_startup_restore_queue",
        |runner| async {
            let Some(queue) = runner.child(QUEUE).await? else {
                return Ok(0);
            };
            let mut count = 0;
            while queue.is_true().await? {
                let Some(event) = queue.make("pop", [0]).await? else {
                    continue;
                };
                // One bad message must not stop the others.
                let text = "Startup-restore queued replay failed; continuing drain";
                if let Some(true) = quiet(runner, "warning", text, replay(runner, &event)).await? {
                    count += 1;
                }
            }
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_startup_warmup",
        |runner| async {
            const TASK: &str = "_startup_warmup_task";
            if runner.function::<f64>(WARMUP_LIMIT, ()).await? <= 0.0 {
                return runner.set(TASK, Value::Null).await;
            }
            let work = runner.later("_warm_turn_prerequisites", ()).await?;
            let task = runner.other(ENSURE_FUTURE).later("", [work]).await?;
            runner.set(TASK, task).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._run_boot_probe_in_launch_scope",
        |runner| async {
            if is_on(runner, "config.multiplex_profiles").await? {
                let scope = runner.other("gateway.run:_async_profile_runtime_scope");
                let home: Value = runner
                    .function("hermes_constants:get_hermes_home", ())
                    .await?;
                match except(scope.within("", [home], probe(runner)).await)? {
                    Ok(found) => return Ok(found),
                    Err(error) => {
                        // Without its profile, the look works as with only one profile.
                        let look = (runner.given("fn"), "__name__", runner.given("fn"));
                        let name: Value = runner.function("builtins:getattr", look).await?;
                        let name = text_of(runner, &name).await?;
                        let text = format!(
                            "multiplex launch-scope entry failed for boot probe {name}; running unscoped"
                        );
                        log(runner, "debug", &text, &error).await?;
                    }
                }
            }
            probe(runner).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._warm_turn_prerequisites",
        |runner| async {
            let text = "Turn-machinery warm-up failed; first inbound turn will initialize lazily";
            let warm = async {
                let start: f64 = runner.function(MONOTONIC, ()).await?;
                let warm = runner.other("gateway.run:_warm_turn_machinery_sync");
                let count: Value = runner
                    .call("_run_boot_probe_in_launch_scope", [warm])
                    .await?;
                let end: f64 = runner.function(MONOTONIC, ()).await?;
                tracing::info!(
                    "Turn machinery warmed in {:.1}s ({count} tool schema(s) materialized)",
                    end - start
                );
                Ok(())
            };
            quiet(runner, "warning", text, warm).await?;
            // The first chat would wait about two seconds for this. Nobody waits for it here.
            let warm = runner.other("agent.process_bootstrap:warm_openai_sdk");
            let task = runner
                .other(LOOP)
                .part_of("", ())
                .await?
                .later("run_in_executor", (Value::Null, warm))
                .await?;
            runner.set("_sdk_warmup_task", task).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._await_startup_warmup",
        |runner| async {
            let Some(task) = runner.child("_startup_warmup_task").await? else {
                return Ok(());
            };
            if task.call("done", ()).await? {
                return Ok(());
            }
            let limit: f64 = runner.function(WARMUP_LIMIT, ()).await?;
            if limit <= 0.0 {
                return Ok(());
            }
            let text = "Turn-machinery warm-up still running after %.0fs; opening inbound gate anyway — the first turn may \
                    see lazily initialized machinery (#99373). Warm-up continues in the background.";
            let late = "boot turn-machinery warm-up failed after gate release";
            wait_or_go_on(runner, vec![task], limit, (text, late)).await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._wait_bounded_or_release",
        |runner, timeout: f64, warn_fmt: String, late_msg: String, level: Value, track: Truth| async {
            let tasks = runner.given("tasks");
            if timeout <= 0.0 {
                let gather = runner.other("gateway.run_startup:asyncio.gather");
                gather
                    .make_named(
                        "",
                        things(&tasks).await?,
                        json!({"return_exceptions": true}),
                    )
                    .await?;
                return runner.made_by("builtins:set", [tasks]).await;
            }
            let how = json!({"timeout": float(timeout)});
            let both = runner
                .other("gateway.run_startup:asyncio.wait")
                .part_of_named("", [&tasks], how)
                .await?;
            let open = match both.item(1).await? {
                Some(open) => things(&open).await?,
                None => Vec::new(),
            };
            if !open.is_empty() {
                let warning = runner.other("gateway.run_startup:logger.warning");
                let mut args = vec![json!(warning), warn_fmt.clone().into(), float(timeout)];
                if warn_fmt.matches('%').count() > 1 {
                    args.push(open.len().into());
                }
                runner.function::<Value>(TO_THREAD, args).await?;
                let late = runner
                    .part_of_named(
                        "_late_failure_callback",
                        [late_msg],
                        json!({"level": level}),
                    )
                    .await?;
                for task in open {
                    task.call::<Value>("add_done_callback", [&late]).await?;
                    if track.0 {
                        runner.later("_retain_background_task", [&task]).await?;
                    }
                }
            }
            both.item(0).await
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._finish_startup_restore",
        |runner| async {
            let done = finish(runner).await;
            // New messages must come through, whatever happened before.
            runner.set("_startup_restore_in_progress", false).await?;
            let count = done?;
            if is_true(&count) {
                tracing::info!("Drained {count} inbound message(s) queued during startup restore");
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._late_failure_callback",
        |call, message: Value, level: Value| async {
            let known = json!({"message": message, "level": level});
            Live::name(call, TO_THREAD)
                .callback(REPORT, known, &["task"])
                .await
        }
    ),
    inner!(REPORT, |call, message: Value, level: Value| async {
        let task = Live::argument(call, "task");
        if task.call("cancelled", ()).await? {
            return Ok(());
        }
        if let Some(error) = task.make("exception", ()).await? {
            let write = task.other("gateway.run_startup:logger.log");
            write
                .call_named::<Value>("", (level, message), json!({"exc_info": error}))
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
    method!(
        "gateway.run_startup:GatewayStartupMixin._await_startup_boot_sends",
        |runner, planned_restart_notification_pending: Value| async {
            // The rows must have their owner before the first send, or a turn would run again.
            let claimed: Value = runner.call("_claim_pending_obligations", ()).await?;
            let known = json!({
                "self": runner, "claimed": claimed,
                "planned_restart_notification_pending": planned_restart_notification_pending,
            });
            let Some(send) = runner.callback(BOOT_SENDS, known, &[]).await? else {
                return Ok(());
            };
            let send = send.later("", ()).await?;
            let Some(task) = runner.other(CREATE_TASK).later("", [send]).await? else {
                return Ok(());
            };
            let limit: f64 = runner.function(RESTORE_LIMIT, ()).await?;
            if limit <= 0.0 {
                wait_for(&task).await?;
                return Ok(());
            }
            let text = "Boot-path sends still running after %.0fs; releasing inbound gate so other platforms are not \
                        frozen. Restart notification / obligation redelivery continue in the background.";
            let late = "background boot-path send failed after gate release: see traceback";
            let tasks = Set {
                items: vec![task],
                is_frozen: false,
            };
            let args = (tasks, float(limit), text, late);
            runner
                .make_named("_wait_bounded_or_release", args, json!({"track": true}))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        BOOT_SENDS,
        |call, claimed: Value, planned_restart_notification_pending: Truth| async {
            let runner = Live::argument(call, "self");
            runner
                .call::<Value>("_send_restart_notification", ())
                .await?;
            if planned_restart_notification_pending.0 {
                let replay = "_replay_pending_planned_restart_notification";
                runner.call::<Value>(replay, ()).await?;
            }
            runner
                .call::<Value>("_redeliver_claimed_obligations", [claimed])
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
];

/// Goes on with one turn that a crash cut, and waits for its end.
async fn resume(runner: &Live<'_>, key: &Value) -> Step<()> {
    let (adapter, event) = (runner.given("adapter"), runner.given("event"));
    let is_old = "gateway.run_restored_delivery:startup_resume_superseded";
    let is_old: Value = runner.function(is_old, (runner, &event, key)).await?;
    if is_true(&is_old) {
        return Ok(());
    }
    let prime = "gateway.run_startup:prime_revived_egress";
    runner.function::<Value>(prime, (&adapter, &event)).await?;
    adapter.call::<Value>("handle_message", [&event]).await?;
    let Some(tasks) = adapter.child("_session_tasks").await? else {
        return Ok(());
    };
    if !tasks.is_one_of(&["builtins:dict"]).await? {
        return Ok(());
    }
    if let Some(task) = tasks.later("get", [key]).await? {
        let shield = runner.other("gateway.run_startup:asyncio.shield");
        shield.make("", [task]).await?;
    }
    Ok(())
}

/// Frees the place that waits for the agent of this turn. Another turn can have the place already.
async fn free_place(runner: &Live<'_>, key: &Value) -> Step<()> {
    let state = runner.make("_peek_session_state", [key]).await?;
    let Some(state) = state else {
        return Ok(());
    };
    let about: Value = runner.given("event").field("metadata").await?;
    let claimed = about.get("resume_claim_ts").filter(|time| !time.is_null());
    let Some(agent) = state.child("turn.agent").await? else {
        return Ok(());
    };
    if !agent.same(&runner.other(PENDING)).await? {
        return Ok(());
    }
    if let Some(claimed) = claimed {
        let start: Value = state.field("turn.started_ts").await?;
        if start != *claimed {
            return Ok(());
        }
    }
    runner
        .call::<Value>("_release_running_agent_state", [key])
        .await?;
    Ok(())
}

/// Gives a message that waited to its chat app. Returns whether the app took it.
async fn replay(runner: &Live<'_>, event: &Live<'_>) -> Step<bool> {
    let source = event.child("source").await?;
    let adapter = runner.make("_intake_adapter_for", [&source]).await?;
    let Some(adapter) = adapter else {
        let app: Option<Value> = match &source {
            Some(source) => source.known_field("platform.value").await?,
            None => None,
        };
        let app = text_of(runner, &app.unwrap_or_default()).await?;
        tracing::warn!("Dropping startup-restore queued message: adapter unavailable for {app}");
        return Ok(false);
    };
    // With this mark the message does not wait again.
    except(event.set("_hermes_startup_restore_replay", true).await)?.ok();
    adapter.call::<Value>("handle_message", [event]).await?;
    Ok(true)
}

/// Does the look on another thread, with the settings of this moment.
async fn probe<'a>(runner: &Live<'a>) -> Step<Option<Live<'a>>> {
    let run_in = runner.other(LOOP).part_of("", ()).await?;
    let context = runner
        .other("gateway.run_startup:copy_context")
        .part_of("", ())
        .await?;
    let run = context.part("run").await?;
    let args = (Value::Null, run, runner.given("fn"));
    run_in.make("run_in_executor", args).await
}

/// Waits for the tasks until the limit, and goes on without them then. The second text is for a late error.
async fn wait_or_go_on<'a>(
    runner: &Live<'a>,
    tasks: Vec<Live<'a>>,
    limit: f64,
    (text, late): (&str, &str),
) -> Step<Option<Live<'a>>> {
    let tasks = Set {
        items: tasks,
        is_frozen: false,
    };
    let args = (tasks, float(limit), text, late);
    runner
        .make_named("_wait_bounded_or_release", args, json!({"level": DEBUG}))
        .await
}

/// Waits for the old turns, warms up, and then gives the waiting messages out. Returns their number.
async fn finish(runner: &Live<'_>) -> Step<Value> {
    let tasks = match runner.child(TASKS).await? {
        Some(tasks) => things(&tasks).await?,
        None => Vec::new(),
    };
    if !tasks.is_empty() {
        let limit: f64 = runner.function(RESTORE_LIMIT, ()).await?;
        let text = "Startup-restore gate released after %.0fs with %d boot auto-resume turn(s) still running; draining \
                    inbound queue now (resume slots already claimed, so no duplicate agents). Slow turn(s) continue \
                    in the background.";
        let late = "background startup auto-resume task failed after gate release";
        let done = wait_or_go_on(runner, tasks, limit, (text, late)).await?;
        let late = ["startup auto-resume task failed"];
        let report = runner
            .part_of_named("_late_failure_callback", late, json!({"level": DEBUG}))
            .await?;
        if let Some(done) = done {
            for task in things(&done).await? {
                report.call::<Value>("", [task]).await?;
            }
        }
    }
    runner.set(TASKS, json!([])).await?;
    runner.call::<Value>("_await_startup_warmup", ()).await?;
    runner.call("_drain_startup_restore_queue", ()).await
}
