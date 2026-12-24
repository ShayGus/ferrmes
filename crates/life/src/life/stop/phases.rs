//! The steps of the end of the gateway, in their order. Each step belongs to `_stop_impl` of Hermes.
//!
//! What the steps know is in an object of Python, because the watchdog of Python writes it down when a step hangs.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    log,
    objects::{is_on, method, pairs, text_of, things},
    settings::{leash, leash_for},
    work::{count, helpers, managed},
};
use crate::{
    access::settings::{as_float, float},
    commands::step::{Step, except, is_a},
    python::{is_true, repr},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Tuple, to_text},
    },
};

const IMPL: &str = "gateway.run_shutdown:GatewayShutdownMixin._stop_impl";
const SNAPSHOT: &str = "gateway.run_shutdown:GatewayShutdownMixin._stop_impl.<locals>.<lambda>";
const SETTLE_NOTICE: &str = "gateway.run_shutdown:settle_home_online_notice_debt";
const DRAIN_LIMIT: &str = "gateway.run_shutdown:effective_stop_drain_timeout";
const WATCHDOG_DELAY: &str = "gateway.run_shutdown:resolve_shutdown_watchdog_delay";
const SLEEP: &str = "gateway.run_shutdown:asyncio.sleep";
const LOOP: &str = "gateway.run_shutdown:asyncio.get_running_loop";
const MONOTONIC: &str = "gateway.run_shutdown:time.monotonic";
/// The seconds between two looks at the open work.
const PAUSE: f64 = 0.1;

/// A step of the end. The work gets the gateway, and what the steps know.
macro_rules! step {
    ($name:literal, |$runner:ident, $known:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            let $known = &Known(Live::argument(call, "ctx"));
            $work.await
        })
    };
}

pub(in crate::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_shutdown:_active_async_delegation_count",
        |call| async {
            let count = Live::name(call, "agent.subagents.background:active_count");
            Ok::<_, HermesError>(match except(count.call("", ()).await)? {
                Ok(count) => count,
                Err(_) => json!(0),
            })
        }
    ),
    // Does not let an error go on, and writes it into the log.
    flow!(
        "gateway.run_shutdown:_log_suppressed",
        |call, exc_info: Value| async {
            let text = Live::argument(call, "msg");
            let Err(error) = call.give::<IgnoredAny>(Value::Null).await else {
                return Ok(());
            };
            if !is_a(&text, &error, &["builtins:Exception"]).await? {
                return Err(error);
            }
            let mut args = vec![json!(text.given("level")), json!(text)];
            for arg in text.given("args").items().await? {
                args.push(json!(arg));
            }
            let mut about = json!({});
            if is_true(&exc_info) {
                about["exc_info"] = json!(error);
            } else {
                args.push(json!(error));
            }
            let log = text.other("gateway.run_shutdown:logger");
            log.call_named::<IgnoredAny>("log", args, about)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._StopContext.elapsed",
        |call| async {
            let known = Live::argument(call, "self");
            let start: Option<f64> = known.field("started_at").await?;
            let now: f64 = known.function(MONOTONIC, ()).await?;
            Ok::<_, HermesError>(start.map_or(0.0, |start| now - start))
        }
    ),
    step!(
        "GatewayShutdownMixin._stop_begin_teardown",
        |runner, known| async { begin(runner, known).await }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._drain_active_agents",
        |call, timeout: Value, cron_timeout: Value| async {
            let runner = Live::argument(call, "self");
            wait_for_work(&runner, &timeout, &cron_timeout).await
        }
    ),
    step!(
        "GatewayShutdownMixin._stop_drain_active_work",
        |runner, known, timeout: Value| async { drain(runner, known, &timeout).await }
    ),
    step!(
        "GatewayShutdownMixin._stop_interrupt_remaining_work",
        |runner, known| async { interrupt_rest(runner, known).await }
    ),
    step!(
        "GatewayShutdownMixin._stop_finalize_agents_and_adapters",
        |runner, known| async { end_agents_and_apps(runner, known).await }
    ),
    step!(
        "GatewayShutdownMixin._stop_release_runtime_state",
        |runner, known| async { release(runner, known).await }
    ),
    step!(
        "GatewayShutdownMixin._stop_quiesce_and_close_session_dbs",
        |runner, known, timeout: Value| async { close_stores(runner, known, &timeout).await }
    ),
    step!(
        "GatewayShutdownMixin._stop_persist_exit_state",
        |runner, known| async { write_the_end(runner, known).await }
    ),
    step!(
        "GatewayShutdownMixin._shutdown_watchdog_snapshot",
        |runner, known| async {
            let is_set = async |name: &str| {
                let value: Value = runner.field(name).await?;
                Ok::<_, HermesError>(is_true(&value))
            };
            let has_begun = known.0.field::<Option<f64>>("started_at").await?.is_some();
            let limit: Option<Value> = runner.known_field("_launchd_exit_timeout_s").await?;
            Ok::<_, HermesError>(json!({
                "restart_requested": is_set("_restart_requested").await?,
                "draining": is_set("_draining").await?,
                "running": is_set("_running").await?,
                "active_agents": count(runner, "_running_agent_count").await?,
                "active_cron_jobs": count(runner, "_active_cron_job_count").await?,
                "active_api_runs": count(runner, "_active_api_run_count").await?,
                "active_deferred_agent_workers": known.workers().await?,
                "restart_drain_timeout": runner.field::<Value>("_restart_drain_timeout").await?,
                "effective_drain_timeout": runner.function::<Value>(DRAIN_LIMIT, [runner]).await?,
                "launchd_exit_timeout_s": limit,
                "watchdog_delay_s": float(leash(runner).await?),
                "phase_elapsed_s": if has_begun { Some(known.elapsed().await?) } else { None },
            }))
        }
    ),
    flow!(IMPL, |call| async {
        stop(&Live::argument(call, "self")).await
    }),
    inner!(SNAPSHOT, |call| async {
        let runner = Live::argument(call, "self");
        let snapshot = "gateway.run:GatewayRunner._shutdown_watchdog_snapshot";
        runner
            .function::<Value>(snapshot, (&runner, runner.given("ctx")))
            .await
    }),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin.stop",
        |call, restart: Value, detached_restart: Value, service_restart: Value| async {
            let runner = Live::argument(call, "self");
            if let Some(guards) = method(&runner, "_stop_loop_liveness_guards").await? {
                guards.call::<Value>("", ()).await?;
            }
            if is_true(&restart) {
                runner.set("_restart_requested", true).await?;
                runner.set("_restart_detached", detached_restart).await?;
                runner.set("_restart_via_service", service_restart).await?;
            }
            if runner.child("_stop_task").await?.is_none() {
                let stop = runner.other("gateway.run:GatewayRunner._stop_impl");
                let stop = stop.later("", [&runner]).await?;
                let start = runner.other("gateway.run_shutdown:asyncio.create_task");
                runner
                    .set("_stop_task", start.later("", [stop]).await?)
                    .await?;
            }
            // Everyone who wants the end waits for the same one.
            runner
                .other("operator:attrgetter")
                .part_of("", ["_stop_task"])
                .await?
                .call::<Value>("", [&runner])
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin.wait_for_shutdown",
        |call| async {
            Live::argument(call, "self")
                .call::<Value>("_shutdown_event.wait", ())
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_shutdown:GatewayShutdownMixin._quiet_step",
        |call, label: String| async {
            let work = Live::argument(call, "fn");
            Ok::<_, HermesError>(match except(work.make("", ()).await)? {
                Ok(done) => done,
                Err(error) => {
                    tracing::debug!("{label}: {}", error.text());
                    None
                }
            })
        }
    ),
];

/// What the steps know: a `_StopContext`.
struct Known<'a>(Live<'a>);

impl Known<'_> {
    /// The seconds since the end began.
    async fn elapsed(&self) -> Step<f64> {
        self.0.call("elapsed", ()).await
    }

    /// The workers that went on after their answer had ended.
    async fn workers(&self) -> Step<i64> {
        self.0.call("deferred_count", ()).await
    }

    async fn log(&self, what: &str) -> Step<()> {
        let elapsed = self.elapsed().await?;
        tracing::info!("Shutdown phase: {what} at +{elapsed:.2}s");
        Ok(())
    }
}

/// Takes no more messages and says goodbye. The chat apps are still connected.
async fn begin(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    let why = if is_on(runner, "_restart_requested").await? {
        " for restart"
    } else {
        ""
    };
    tracing::info!("Stopping gateway{why}...");
    let now: Value = runner.function(MONOTONIC, ()).await?;
    known.0.set("started_at", now).await?;
    runner.set("_running", false).await?;
    runner
        .call::<Value>("_clear_plugin_message_injector", ())
        .await?;
    runner.set("_draining", true).await?;
    runner
        .function::<Value>("gateway.run_runtime:drain_gateway_runtime", [runner])
        .await?;
    runner
        .call::<Value>("_mark_api_runs_shutdown_requested", ())
        .await?;
    if let Some(stop) = method(runner, "_stop_hosted_room_worker").await? {
        let limit = json!({"timeout": 5.0});
        match except(stop.call_named::<Value>("", (), limit).await)? {
            Ok(is_done) if is_true(&is_done) => {}
            Ok(_) => tracing::warn!(
                "Group Chat worker is still settling durable work; the next gateway start will recover it"
            ),
            Err(error) => {
                let text = "Group Chat worker could not stop cleanly; the next gateway start will recover durable work";
                log(runner, "warning", text, &error).await?;
            }
        }
    }
    if let Some(stop) = method(runner, "_stop_systemd_watchdog").await? {
        stop.call::<Value>("", ()).await?;
    }
    for step in [
        "_cancel_secondary_profile_reconnect_tasks",
        "_notify_active_sessions_of_shutdown",
    ] {
        runner.call::<Value>(step, ()).await?;
    }
    // The service manager can kill the gateway while it waits for the work. The chats got their goodbye already.
    runner.function::<Value>(SETTLE_NOTICE, [runner]).await?;
    known.log("notify_active_sessions done").await
}

type Counts = Tuple<(i64, i64, i64, i64, i64)>;

/// Waits until all work ends or its time is over. An answer in a chat goes on after a restart, but a timed job, a
/// request to the HTTP server and a helper of the agent would be lost, so they get their own time.
async fn wait_for_work<'a>(
    runner: &Live<'a>,
    timeout: &Value,
    jobs_timeout: &Value,
) -> Step<Tuple<(Live<'a>, bool)>> {
    let answers = runner.part_of("_snapshot_running_agents", ()).await?;
    let clock = runner.other(LOOP).part_of("", ()).await?;
    let time = async || clock.call::<f64>("time", ()).await;
    let work = async || {
        let counts: Counts = runner.call("_drain_work_counts", ()).await?;
        Ok::<_, HermesError>(counts.items)
    };
    let write = async || {
        runner
            .call::<Value>("_update_runtime_status", ["draining"])
            .await
    };
    let is_any = |(answers, jobs, requests, workers, helpers): (i64, i64, i64, i64, i64)| {
        [answers, jobs, requests, workers, helpers] != [0; 5]
    };
    let mut last_write = time().await?;
    let mut last = work().await?;
    write().await?;
    if !is_any(last) && !runner.part("_running_agents").await?.is_true().await? {
        return Ok(Tuple {
            items: (answers, false),
        });
    }
    let seconds = |value: &Value| {
        let text = "this is no time in seconds";
        as_float(value).ok_or_else(|| HermesError::new("builtins:TypeError", text))
    };
    let start = time().await?;
    let end = start + seconds(timeout)?;
    let jobs_end = if jobs_timeout.is_null() {
        end
    } else {
        start + seconds(jobs_timeout)?
    };
    loop {
        let now = time().await?;
        let (answers, jobs, requests, workers, helpers) = work().await?;
        let waits_for_answers = (answers != 0 || workers != 0) && now < end;
        let waits_for_others = (jobs != 0 || requests != 0 || helpers != 0) && now < jobs_end;
        if !waits_for_answers && !waits_for_others {
            break;
        }
        let (now, counts) = (time().await?, work().await?);
        if counts != last || now - last_write >= 1.0 {
            write().await?;
            (last, last_write) = (counts, now);
        }
        runner.function::<Value>(SLEEP, [PAUSE]).await?;
    }
    let is_late = is_any(work().await?);
    write().await?;
    Ok(Tuple {
        items: (answers, is_late),
    })
}

async fn drain(runner: &Live<'_>, known: &Known<'_>, timeout: &Value) -> Step<()> {
    let marked: Vec<Value> = runner
        .function(
            "gateway.run:GatewayRunner._mark_running_sessions_resume_pending",
            (runner, "pre-drain mark_resume_pending"),
        )
        .await?;
    let counts = async || {
        let jobs = count(runner, "_active_cron_job_count").await?;
        let requests = count(runner, "_active_api_run_count").await?;
        let workers = known.workers().await?;
        Ok::<_, HermesError>((jobs, requests, workers, helpers(runner).await?))
    };
    let (jobs, requests, workers, helpers) = counts().await?;
    let jobs_wish = match runner.known_field::<Value>("_cron_drain_timeout").await? {
        Some(wish) => wish,
        None => {
            runner
                .other("gateway.run_shutdown:DEFAULT_GATEWAY_CRON_DRAIN_TIMEOUT")
                .field("")
                .await?
        }
    };
    let limit = json!({
        "watchdog_delay": float(leash_for(runner, timeout).await?), "elapsed": known.elapsed().await?,
    });
    let jobs_limit: Value = runner
        .other("gateway.run_shutdown:resolve_cron_drain_budget")
        .call_named("", (timeout, &jobs_wish), limit)
        .await?;
    let seconds = |value: &Value| as_float(value).unwrap_or_default();
    if (jobs != 0 || requests != 0 || helpers != 0) && seconds(&jobs_limit) > seconds(timeout) {
        let (most, wish, time) = (seconds(&jobs_limit), seconds(&jobs_wish), seconds(timeout));
        tracing::info!(
            "Shutdown drain: {jobs} in-flight cron job(s), {requests} api_server run(s), {helpers} background \
             delegation(s) — waiting up to {most:.0}s for them (cron_drain_timeout={wish:.0}s, \
             restart_drain_timeout={time:.0}s)"
        );
    }
    let time = async || runner.function::<f64>(MONOTONIC, ()).await;
    let start = time().await?;
    let result = runner
        .part_of("_drain_active_agents", (timeout, &jobs_limit))
        .await?;
    let answers = result.item(0).await?;
    let is_late: Value = result.value(1).await?;
    known.0.set("active_agents", &answers).await?;
    known.0.set("timed_out", &is_late).await?;
    let took = time().await? - start;
    known.0.set("drain_elapsed", took).await?;
    let at_start = match &answers {
        Some(answers) => answers.length().await?,
        None => 0,
    };
    let (elapsed, open) = (
        known.elapsed().await?,
        count(runner, "_running_agent_count").await?,
    );
    let (jobs_now, requests_now, workers_now, helpers_now) = counts().await?;
    let late = repr(&is_late);
    tracing::info!(
        "Shutdown phase: drain done at +{elapsed:.2}s (drain took {took:.2}s, timed_out={late}, \
         active_at_start={at_start}, active_now={open}, cron_at_start={jobs}, cron_now={jobs_now}, \
         api_at_start={requests}, api_now={requests_now}, deferred_at_start={workers}, deferred_now={workers_now}, \
         deleg_at_start={helpers}, deleg_now={helpers_now})"
    );
    if is_true(&is_late) {
        return Ok(());
    }
    let running = runner.part("_running_agents").await?;
    for key in marked {
        if running.call("__contains__", [&key]).await? {
            continue;
        }
        // This answer ended in time, so the next gateway has nothing to go on with.
        let clear = "async_session_store.clear_resume_pending";
        if let Err(error) = except(runner.call::<Value>(clear, [&key]).await)? {
            let key = text_of(runner, &key).await?;
            let error = error.text();
            tracing::debug!("clear_resume_pending after drain failed for {key}: {error}");
        }
    }
    Ok(())
}

/// The time for the work is over. The agents stop, and then their programs end.
async fn interrupt_rest(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    let took: f64 = known.0.field("drain_elapsed").await?;
    let (answers, jobs, requests, workers) = (
        count(runner, "_running_agent_count").await?,
        count(runner, "_active_cron_job_count").await?,
        count(runner, "_active_api_run_count").await?,
        known.workers().await?,
    );
    tracing::warn!(
        "Gateway drain timed out after {took:.1}s with {answers} active agent(s), {jobs} in-flight cron job(s), \
         {requests} api_server run(s), and {workers} deferred agent worker(s); interrupting remaining work."
    );
    let stuck = runner.part_of("_snapshot_running_agents", ()).await?;
    let stuck = runner.other("builtins:list").part_of("", [stuck]).await?;
    let strikes = runner
        .other("builtins:dict.fromkeys")
        .part_of("", [&stuck])
        .await?;
    known.0.set("stuck_strikes", &strikes).await?;
    if stuck.length().await? > 0 {
        let note = async {
            let age: Value = runner
                .function("gateway.session_lifecycle:crash_turn_max_age", ())
                .await?;
            let found = runner
                .make_named(
                    "async_session_store.turn_strikes",
                    [age],
                    json!({"keys": stuck}),
                )
                .await?;
            strikes.call::<Value>("update", [found]).await
        };
        if let Err(error) = except(note.await)? {
            tracing::debug!("Stuck-turn snapshot failed: {}", error.text());
        }
    }
    // First the mark in the store, then the interrupt: so the next message goes on with the answer.
    let class = |name: &str| runner.other(&format!("gateway.run:GatewayRunner.{name}"));
    class("_mark_running_sessions_resume_pending")
        .call::<Value>("", (runner, "mark_resume_pending"))
        .await?;
    let reason: Value = class("_shutdown_interrupt_reason")
        .call("", [runner])
        .await?;
    let interrupt = async || {
        runner
            .call::<Value>("_interrupt_running_agents", [&reason])
            .await
    };
    interrupt().await?;
    let grace: Value = class("_post_interrupt_grace_timeout")
        .call("", [runner])
        .await?;
    let grace = as_float(&grace).unwrap_or_default();
    let clock = runner.other(LOOP).part_of("", ()).await?;
    let time = async || clock.call::<f64>("time", ()).await;
    let end = time().await? + grace;
    tracing::info!("Shutdown phase: allowing {grace:.1}s for interrupted agents to unwind");
    let is_open = async || {
        Ok::<_, HermesError>(
            runner.part("_running_agents").await?.is_true().await?
                || managed(runner).await? != 0
                || count(runner, "_active_api_run_count").await? != 0
                || known.workers().await? != 0,
        )
    };
    let mut is_still_open = is_open().await?;
    while is_still_open && time().await? < end {
        runner
            .call::<Value>("_update_runtime_status", ["draining"])
            .await?;
        runner.function::<Value>(SLEEP, [PAUSE]).await?;
        is_still_open = is_open().await?;
    }
    if is_still_open {
        // A new agent can come after the first interrupt.
        interrupt().await?;
        tracing::debug!("Re-signaled interrupt for work still live at settle-window exit");
    }
    let jobs: Value = class("_stop_kill_tool_subprocesses_off_loop")
        .call("", ["post-interrupt"])
        .await?;
    known.log("post-interrupt tool kill done").await?;
    let tell = runner.call::<Value>("_notify_interrupted_cron_jobs", [jobs]);
    if let Err(error) = except(tell.await)? {
        tracing::debug!("Cron interrupt notification failed: {}", error.text());
    }
    known.log("cron interrupt notices done").await
}

/// Ends the agents and disconnects the chat apps.
async fn end_agents_and_apps(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    if is_on(runner, "_restart_requested").await? && is_on(runner, "_restart_detached").await? {
        let launch = runner.call::<Value>("_launch_detached_restart_command", ());
        if let Err(error) = except(launch.await)? {
            let error = error.text();
            tracing::error!("Failed to launch detached gateway restart: {error}");
        }
    }
    let answers = known.0.child("active_agents").await?;
    runner
        .call::<Value>("_finalize_shutdown_agents", [answers])
        .await?;
    end_kept_agents(runner).await?;
    if let Some(cancel) = runner
        .child("_cancel_process_completion_batch_tasks")
        .await?
    {
        cancel.call::<Value>("", ()).await?;
    }
    for (platform, adapter) in apps(&runner.part("adapters").await?).await? {
        runner
            .call::<Value>("_bounded_adapter_teardown", (adapter, platform))
            .await?;
    }
    if let Some(profiles) = runner.child("_profile_adapters").await? {
        for (profile, adapters) in pairs(&profiles).await? {
            let Some(adapters) = adapters else {
                continue;
            };
            for (platform, adapter) in apps(&adapters).await? {
                let profile = json!({"profile": profile});
                runner
                    .call_named::<Value>("_bounded_adapter_teardown", (adapter, platform), profile)
                    .await?;
            }
            adapters.call::<Value>("clear", ()).await?;
        }
        profiles.call::<Value>("clear", ()).await?;
    }
    known.log("all adapters disconnected").await
}

/// Each app with its adapter. An adapter that breaks takes itself out of the dictionary, so this is a copy.
async fn apps<'a>(adapters: &Live<'a>) -> Step<Vec<(Option<Live<'a>>, Option<Live<'a>>)>> {
    let mut found = Vec::new();
    for pair in things(&adapters.part_of("items", ()).await?).await? {
        found.push((pair.item(0).await?, pair.item(1).await?));
    }
    Ok(found)
}

/// The agents without work wait for the next message of their chat. Their memory service must know that they end.
async fn end_kept_agents(runner: &Live<'_>) -> Step<()> {
    let (lock, kept) = (
        runner.child("_agent_cache_lock").await?,
        runner.child("_agent_cache").await?,
    );
    let (Some(lock), Some(kept)) = (lock, kept) else {
        return Ok(());
    };
    let take = async {
        let agents = pairs(&kept).await?;
        kept.call::<Value>("clear", ()).await?;
        Ok(agents)
    };
    for (key, entry) in lock.hold("", take).await? {
        let agent = match entry {
            Some(entry) if entry.is_one_of(&["builtins:tuple"]).await? => entry.item(0).await?,
            entry => entry,
        };
        let about = json!({"context": "shutdown idle-cache", "session_key": key});
        runner
            .call_named::<Value>("_cleanup_agent_resources_off_loop", [agent], about)
            .await?;
    }
    Ok(())
}

/// Ends the tasks in the background, saves the messages that nobody read yet, and empties the chats.
async fn release(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    let tasks = runner.part("_background_tasks").await?;
    let own = [
        runner.child("_stop_task").await?,
        runner.child("_restart_task").await?,
    ];
    for task in things(&tasks).await? {
        // The restart waits for the stop. A cancel of it would come here and break the end.
        let mut is_own = false;
        for own in own.iter().flatten() {
            is_own |= task.same(own).await?;
        }
        if !is_own {
            task.call::<Value>("cancel", ()).await?;
        }
    }
    tasks.call::<Value>("clear", ()).await?;
    runner
        .function::<Value>(
            "gateway.run_watchers:drain_pending_cache_releases",
            [runner],
        )
        .await?;
    // The adapter knows its requests, and it is gone after this.
    let requests = count(runner, "_active_api_run_count").await?;
    known.0.set("api_live", requests).await?;
    runner.call::<Value>("adapters.clear", ()).await?;
    let running = runner.part("_running_agents").await?;
    let keys: Vec<Value> = runner.function("builtins:list", [&running]).await?;
    for key in keys {
        runner
            .call::<Value>("_release_running_agent_state", [key])
            .await?;
    }
    let waiting = runner.part("_pending_messages").await?;
    let sessions = runner.child("__dict__").await?;
    let sessions = match sessions {
        Some(fields) => fields.make("get", ["_sessions"]).await?,
        None => None,
    };
    let sessions = match &sessions {
        Some(sessions) => pairs(sessions).await?,
        None => Vec::new(),
    };
    save_messages(runner, &waiting, &sessions).await?;
    running.call::<Value>("clear", ()).await?;
    waiting.call::<Value>("clear", ()).await?;
    for (_, state) in &sessions {
        let Some(state) = state else {
            continue;
        };
        let turn = state.part("turn").await?;
        turn.set("lease", ()).await?;
        turn.set("started_ts", 0.0).await?;
        turn.set("busy_ack_ts", 0.0).await?;
        state.part("persistent").await?.set("approvals", ()).await?;
    }
    runner.call::<Value>("_shutdown_event.set", ()).await?;
    // A tool can have started a program again since the first time.
    runner
        .function::<Value>(
            "gateway.run:GatewayRunner._stop_kill_tool_subprocesses_off_loop",
            ["final-cleanup"],
        )
        .await?;
    known.log("final-cleanup tool kill done").await?;
    let clean = "agent.auxiliary_client:shutdown_cached_clients";
    if let Err(error) = except(runner.function::<Value>(clean, ()).await)? {
        tracing::debug!("shutdown_cached_clients error: {}", error.text());
    }
    Ok(())
}

/// Writes the messages that wait for an answer into files. When the store is broken, they are the only copy.
async fn save_messages(
    runner: &Live<'_>,
    waiting: &Live<'_>,
    sessions: &[(Value, Option<Live<'_>>)],
) -> Step<()> {
    let why = json!({"reason": "shutdown"});
    let save = async {
        let copy = runner.other("builtins:dict").part_of("", [waiting]).await?;
        runner
            .other("gateway.shutdown_flush:flush_pending_to_file")
            .call_named::<Value>("", [copy], why.clone())
            .await
    };
    drop(except(save.await)?);
    let save = async {
        let mut queues = Vec::new();
        for (key, state) in sessions {
            let Some(state) = state else {
                continue;
            };
            let queue = state.part("conversation.queued_events").await?;
            if queue.is_true().await? {
                let queue = runner.other("builtins:list").part_of("", [queue]).await?;
                queues.push(Tuple {
                    items: (key, queue),
                });
            }
        }
        let queues = runner.other("builtins:dict").part_of("", [queues]).await?;
        runner
            .other("gateway.shutdown_flush:flush_overflow_to_file")
            .call_named::<Value>("", [queues], why.clone())
            .await
    };
    drop(except(save.await)?);
    Ok(())
}

/// Closes the store, but only when nothing writes into it any more. A write after the close would open the store again
/// and can break it. An open store repairs itself at the next start.
async fn close_stores(runner: &Live<'_>, known: &Known<'_>, timeout: &Value) -> Step<()> {
    let delay: f64 = runner.function(WATCHDOG_DELAY, [timeout]).await?;
    let most: f64 = runner
        .other("gateway.run:_EXECUTOR_QUIESCE_TIMEOUT")
        .field("")
        .await?;
    let most = most.min(delay - known.elapsed().await? - 1.0).max(0.0);
    let class = |name: &str| runner.other(&format!("gateway.run:GatewayRunner.{name}"));
    let open: i64 = class("_shutdown_executor")
        .call_named("", [runner], json!({"drain_timeout": most}))
        .await?;
    if open != 0 {
        tracing::warn!(
            "Shutdown phase: {open} executor worker(s) still running after a {most:.2}s quiesce — skipping the \
             SessionDB close/checkpoint to avoid racing a live write (#101093); handles are left open for SQLite to \
             recover on next open"
        );
        return Ok(());
    }
    known.log("executor quiesced").await?;
    // These writers have their own threads, so the step above does not know them.
    let jobs = count(runner, "_active_cron_job_count").await?;
    let requests: i64 = known.0.field("api_live").await?;
    let threads = count(runner, "_active_api_worker_count").await?;
    let rest = delay - known.elapsed().await? - 1.0;
    let others = known.workers().await?
        + managed(runner).await?
        + class("_delegation_ledger_ops_live")
            .call::<i64>("", [rest])
            .await?;
    if [jobs, requests, threads, others] != [0; 4] {
        tracing::warn!(
            "Shutdown phase: {jobs} cron job(s) / {requests} API-server run(s) / {threads} API-server worker(s) / \
             {others} deferred/authority/ledger worker(s) still running after the executor quiesce — skipping the \
             SessionDB close/checkpoint, leaving state.db open for the live writer (#102198, #116535)"
        );
        return Ok(());
    }
    let mut store = runner.child("_session_db").await?;
    if let Some(outer) = &store
        && let Some(inner) = of(outer, "_db").await?
    {
        store = inner;
    }
    let sessions = runner.child("session_store").await?;
    let second = match &sessions {
        Some(sessions) => sessions.child("_db").await?,
        None => None,
    };
    for store in [store, second].into_iter().flatten() {
        if let Some(close) = store.child("close").await? {
            quiet("SessionDB close error", close.call::<Value>("", ()).await)?;
        }
    }
    if let Some(sessions) = sessions
        && let Some(close) = sessions.child("close_all_db_handles").await?
    {
        quiet(
            "SessionDB handle sweep error",
            close.call::<Value>("", ()).await,
        )?;
    }
    let close = class("close_all_session_db_handles");
    let close = close.call::<Value>("", [runner]).await;
    quiet("Runner SessionDB handle sweep error", close)?;
    let close = async {
        let closed: Value = runner
            .function("persistence_assembly:close_all_stores", ())
            .await?;
        if is_true(&closed) {
            let closed = to_text(&closed).unwrap_or_default();
            tracing::debug!("Closed {closed} shared store(s) at shutdown");
        }
        Ok(())
    };
    quiet("Shared SessionDB close error", close.await)?;
    known.log("SessionDB close done").await
}

/// The object in a field. The outer `None` means that there is no such field.
#[allow(
    clippy::option_option,
    reason = "a field with nothing in it is another thing than no field"
)]
async fn of<'a>(object: &Live<'a>, field: &str) -> Step<Option<Option<Live<'a>>>> {
    let has_field: bool = object.function("builtins:hasattr", (object, field)).await?;
    if !has_field {
        return Ok(None);
    }
    object.child(field).await.map(Some)
}

fn quiet<T>(label: &str, result: Step<T>) -> Step<()> {
    if let Err(error) = except(result)? {
        tracing::debug!("{label}: {}", error.text());
    }
    Ok(())
}

/// Writes how the gateway ended: for the next start, for the service manager and for `hermes gateway status`.
async fn write_the_end(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    let end_export = "gateway.run:_shutdown_gateway_health_export";
    if is_on(runner, "_startup_cleanup_only").await? {
        // The gateway did not start, and the marks of the last one still count.
        runner.function::<Value>(end_export, [runner]).await?;
        return Ok(());
    }
    if is_true(&known.0.field("timed_out").await?) {
        tracing::info!(
            "Skipping .clean_shutdown marker — drain timed out with interrupted agents; next startup will recover \
             their interrupted turns."
        );
    } else {
        let home: HermesPath = runner.other("gateway.run:_hermes_home").field("").await?;
        let marker = json!({"$path": home.path.join(".clean_shutdown")});
        let touch = runner.function::<Value>("pathlib:Path.touch", [marker]);
        drop(except(touch.await)?);
    }
    let strikes = known.0.part("stuck_strikes").await?;
    if strikes.is_true().await? || has_strikes(runner).await? {
        runner
            .call::<Value>("_increment_restart_failure_counts", [strikes])
            .await?;
    }
    let is_restart = is_on(runner, "_restart_requested").await?;
    let by_service = is_on(runner, "_restart_via_service").await?;
    if is_restart && runner.child("_restart_command_source").await?.is_none() {
        let how = json!({
            "via_service": by_service, "detached": is_on(runner, "_restart_detached").await?,
        });
        let write = runner.other("gateway.restart_notice:write_planned_restart_marker");
        if let Err(error) = except(write.call_named::<Value>("", (), how).await)? {
            let error = error.text();
            tracing::debug!("Failed to write planned restart notification marker: {error}");
        }
    }
    runner.function::<Value>(SETTLE_NOTICE, [runner]).await?;
    if is_restart && by_service {
        let code = runner.other("gateway.run_shutdown:GATEWAY_SERVICE_RESTART_EXIT_CODE");
        runner
            .set("_exit_code", code.field::<Value>("").await?)
            .await?;
        if !is_on(runner, "_exit_reason").await? {
            runner
                .set("_exit_reason", "Gateway restart requested")
                .await?;
        }
    }
    runner.set("_draining", false).await?;
    let state = if is_on(runner, "_signal_initiated_shutdown").await? && !is_restart {
        // A container starts only the gateways that ran at the end.
        tracing::info!(
            "Gateway stopped by an unexpected signal — persisting gateway_state=running so container_boot auto-starts \
             on the next boot (issue #42675)"
        );
        "running"
    } else {
        "stopped"
    };
    let reason: Value = runner.field("_exit_reason").await?;
    runner
        .call::<Value>("_update_runtime_status", (state, reason))
        .await?;
    match except(flush(runner, known).await)? {
        Ok(true) => {}
        Ok(false) => tracing::warn!("Timed out flushing terminal gateway runtime status"),
        Err(error) => {
            let text = "Failed to flush terminal gateway runtime status";
            log(runner, "debug", text, &error).await?;
        }
    }
    runner.function::<Value>(end_export, [runner]).await?;
    let elapsed = known.elapsed().await?;
    tracing::info!("Gateway stopped (total teardown {elapsed:.2}s)");
    Ok(())
}

/// Whether there are counts of an earlier start. A clean end takes them away.
async fn has_strikes(runner: &Live<'_>) -> Step<bool> {
    let Some(path) = method(runner, "_stuck_loop_counts_path").await? else {
        return Ok(false);
    };
    path.part_of("", ()).await?.call("exists", ()).await
}

/// Waits until the status is in its file, but not longer than launchd allows.
async fn flush(runner: &Live<'_>, known: &Known<'_>) -> Step<bool> {
    let mut limit: f64 = 2.0;
    let most: Option<Value> = runner.known_field("_launchd_exit_timeout_s").await?;
    if let Some(most) = most
        .as_ref()
        .filter(|most| most.is_number())
        .and_then(as_float)
        && most > 0.0
        && is_on(runner, "_stop_requested_by_signal").await?
    {
        limit = limit.min(most - known.elapsed().await?).max(0.0);
    }
    let flush = runner.other("gateway.status:flush_runtime_status_async");
    let is_done: Value = flush.call_named("", (), json!({"timeout": limit})).await?;
    Ok(is_true(&is_done))
}

/// All steps, with the watchdog. The watchdog is a thread of Python: it works also when the program hangs.
async fn stop(runner: &Live<'_>) -> Step<()> {
    let done = runner
        .other("gateway.run_shutdown:threading.Event")
        .part_of("", ())
        .await?;
    runner.set("_shutdown_watchdog_done", &done).await?;
    // `int()` is zero, for a gateway of a test that does not count its workers.
    let workers = runner.child("_active_deferred_agent_worker_count").await?;
    let workers = workers.unwrap_or_else(|| runner.other("builtins:int"));
    let known = runner
        .other("gateway.run_shutdown:GatewayShutdownMixin._StopContext")
        .part_of_named("", (), json!({"deferred_count": workers}))
        .await?;
    let known = Known(known);
    let is_test: Option<String> = runner
        .function(
            "gateway.run_shutdown:os.environ.get",
            ["PYTEST_CURRENT_TEST"],
        )
        .await?;
    if is_test.is_none_or(|test| test.is_empty()) {
        let snapshot = json!({"self": runner, "ctx": known.0});
        let snapshot = runner.callback(SNAPSHOT, snapshot, &[]).await?;
        let how = json!({"done_event": done, "snapshot_fn": snapshot, "exit_code": 1});
        let delay: Value = runner
            .function("gateway.run_shutdown:_effective_watchdog_leash", [runner])
            .await?;
        runner
            .other("gateway.run_shutdown:arm_shutdown_watchdog")
            .make_named("", [delay], how)
            .await?;
    }
    let event = runner.child("_shutdown_event").await?;
    runner
        .other("gateway.run_shutdown:disarm_after_teardown")
        .within_named(
            "",
            (done, event),
            json!({"owner": runner}),
            steps(runner, &known),
        )
        .await
}

async fn steps(runner: &Live<'_>, known: &Known<'_>) -> Step<()> {
    let step = async |name: &str| {
        runner
            .other(&format!("gateway.run:GatewayRunner.{name}"))
            .call::<Value>("", (runner, &known.0))
            .await
    };
    let step_for = async |name: &str, timeout: &Value| {
        runner
            .other(&format!("gateway.run:GatewayRunner.{name}"))
            .call::<Value>("", (runner, timeout, &known.0))
            .await
    };
    step("_stop_begin_teardown").await?;
    let timeout: Value = runner.function(DRAIN_LIMIT, [runner]).await?;
    let wish: Value = runner.field("_restart_drain_timeout").await?;
    let seconds = |value: &Value| as_float(value).unwrap_or_default();
    if seconds(&timeout) < seconds(&wish) {
        let limit: Value = runner.field("_launchd_exit_timeout_s").await?;
        let (time, wish, limit) = (seconds(&timeout), seconds(&wish), seconds(&limit));
        tracing::warn!(
            "Shutdown drain capped to {time:.0}s (configured {wish:.0}s) to fit the live launchd exit timeout of \
             {limit:.0}s — launchd SIGKILLs past it"
        );
    }
    step_for("_stop_drain_active_work", &timeout).await?;
    if is_true(&known.0.field("timed_out").await?) {
        step("_stop_interrupt_remaining_work").await?;
    }
    let leash: f64 = runner
        .function("gateway.run_shutdown:_effective_watchdog_leash", [runner])
        .await?;
    let rest = leash - known.elapsed().await?;
    let reason: Value = runner
        .function(
            "gateway.run:GatewayRunner._shutdown_interrupt_reason",
            [runner],
        )
        .await?;
    runner
        .function::<Value>(
            "gateway.run_runtime:settle_gateway_runtime",
            (runner, rest, reason),
        )
        .await?;
    step("_stop_finalize_agents_and_adapters").await?;
    step("_stop_release_runtime_state").await?;
    step_for("_stop_quiesce_and_close_session_dbs", &timeout).await?;
    step("_stop_persist_exit_state").await?;
    Ok(())
}
