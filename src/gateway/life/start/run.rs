//! The steps of the start of the gateway, in their order.

use serde_json::{Value, json};

use super::{SLEEP, method, objects::things, quiet};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow, values::to_text},
};

const FLUSH: &str = "gateway.run_startup:GatewayStartupMixin._start_flush_runtime_status";
const WATCH_PROCESS: &str =
    "gateway.run_startup:GatewayStartupMixin._start_finish_wiring.<locals>.<lambda>";
const PROCESSES: &str = "terminal_backends.process_registry:process_registry";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(FLUSH, |call| async {
        let near = Live::name(call, "gateway.status:flush_runtime_status_async");
        let flush = near.call_named::<Value>("", (), json!({"timeout": 2.0}));
        let text = "Final startup runtime-status flush failed";
        if let Some(is_done) = quiet(&near, "debug", text, flush).await?
            && !is_true(&is_done)
        {
            tracing::warn!("Timed out flushing final startup runtime status");
        }
        Ok::<_, HermesError>(())
    }),
    method!(
        "gateway.run_startup:GatewayStartupMixin.start",
        |runner| async {
            let result = runner.call::<Value>("_start_impl", ()).await;
            // Each way through the start ends here, also one that somebody stopped.
            runner
                .call::<Value>("_start_flush_runtime_status", ())
                .await?;
            result
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_impl",
        |runner| async { start(runner).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_finish_wiring",
        |runner, connected_count: i64| async { finish(runner, connected_count).await }
    ),
    flow!(WATCH_PROCESS, |call| async {
        let runner = Live::argument(call, "self");
        runner
            .call::<Value>("_run_process_watcher", [runner.given("w")])
            .await
    }),
];

async fn must_stop(runner: &Live<'_>) -> Step<bool> {
    let stop: Value = runner
        .call("_abort_startup_if_shutdown_requested", ())
        .await?;
    Ok(is_true(&stop))
}

/// The whole start. The answer is always yes: a start that somebody stopped is no error.
async fn start(runner: &Live<'_>) -> Step<bool> {
    let step = async |name: &str| runner.call::<Value>(name, ()).await;
    tracing::info!("Starting Hermes Gateway...");
    step("_note_boot_platform_signature").await?;
    step("_start_install_faulthandler").await?;
    step("_start_log_startup_environment").await?;
    if must_stop(runner).await? || is_true(&step("_start_check_access_policy").await?) {
        return Ok(true);
    }
    step("_start_recover_previous_run").await?;
    // An app gets messages as soon as it is connected. They wait until the old turns are done.
    runner.set("_startup_restore_in_progress", true).await?;
    runner.set("_startup_restore_queue", json!([])).await?;
    runner.set("_startup_restore_tasks", json!([])).await?;
    step("_start_startup_warmup").await?;
    for field in [
        "_startup_parked_platforms",
        "_startup_ownership_conflict",
        "_startup_secondary_retry_queued",
    ] {
        runner.set(field, false).await?;
    }
    let prepared = runner.part_of("_start_prefilter_platforms", ()).await?;
    let enabled: Value = prepared.value(1).await?;
    if is_true(&prepared.value(0).await?) || must_stop(runner).await? {
        return Ok(true);
    }
    let waiting = prepared.item(3).await?;
    let Some(results) = runner.make("_start_connect_pending", [waiting]).await? else {
        return Ok(true);
    };
    // Other functions add to these two lists, so they are objects of Python.
    let list = runner.other("builtins:list");
    let (for_now, for_ever) = (list.part_of("", ()).await?, list.part_of("", ()).await?);
    let count: Value = runner
        .call(
            "_start_aggregate_connect_results",
            (results, &for_now, &for_ever),
        )
        .await?;
    if must_stop(runner).await? {
        return Ok(true);
    }
    let skipped = prepared.item(2).await?;
    let more = runner
        .part_of("_start_secondary_profiles", (count, skipped))
        .await?;
    let count: Value = more.value(1).await?;
    if is_true(&more.value(0).await?) {
        return Ok(true);
    }
    let errors = (&count, enabled, for_now, for_ever);
    let is_over: Value = runner.call("_start_handle_no_connections", errors).await?;
    if is_true(&is_over) || must_stop(runner).await? {
        return Ok(true);
    }
    let apps = runner.child("adapters").await?;
    runner
        .part("delivery_router")
        .await?
        .set("adapters", apps)
        .await?;
    runner.set("_running", true).await?;
    step("_install_plugin_message_injector").await?;
    // A gateway whose chat apps do not all work says so in its state.
    let state = step("_serving_state").await?;
    runner
        .call::<Value>("_update_runtime_status", [state])
        .await?;
    runner
        .call::<Value>("_start_finish_wiring", [count])
        .await?;
    step("_start_spawn_background_watchers").await?;
    runner
        .other("hermes_cli.observability.shared_metrics_startup:record_process_ready")
        .call_named::<Value>("", ["gateway_boot"], json!({"background": true}))
        .await?;
    tracing::info!("Press Ctrl+C to stop");
    Ok(true)
}

/// The steps after the connection of the apps: the open answers, the old turns, and then the new messages.
async fn finish(runner: &Live<'_>, connected: i64) -> Step<()> {
    let step = async |name: &str| runner.call::<Value>(name, ()).await;
    runner
        .call::<Value>("_start_post_connect_services", [connected])
        .await?;
    runner
        .other("hermes_cli.mem_trim:freeze_boot_heap")
        .call_named::<Value>("", (), json!({"reason": "gateway boot"}))
        .await?;
    if connected > 0 {
        // Discord needs a moment before it takes a message for a thread.
        runner.function::<Value>(SLEEP, [1.0]).await?;
    }
    // The next step takes the mark of the restart away.
    let is_restart: Value = runner
        .function("gateway.run:_restart_notification_pending", ())
        .await?;
    if is_true(&is_restart) {
        runner.set("_booted_from_restart", true).await?;
    }
    let is_planned: Value = runner
        .function("gateway.run:_planned_restart_notification_pending", ())
        .await?;
    let named = json!({"planned_restart_notification_pending": is_planned});
    runner
        .call_named::<Value>("_await_startup_boot_sends", (), named)
        .await?;
    // The messages of the last program get their number in the store before the new ones.
    let recover = "gateway.shutdown_flush:recover_gateway_pending";
    let recover = runner.function::<Value>(recover, [runner]);
    if let Err(error) = except(recover.await)? {
        tracing::warn!("Pending-message recovery failed: {}", error.text());
    }
    step("_schedule_resume_pending_sessions").await?;
    step("_finish_startup_restore").await?;
    let recover = "gateway.run_runtime:recover_gateway_native_sessions";
    runner.function::<Value>(recover, [runner]).await?;
    step("_send_session_db_warning_notifications").await?;
    let events = runner
        .other("gateway.run_startup:asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let install = "gateway.cron_store_notices:install_cron_store_notices";
    runner.function::<Value>(install, (runner, events)).await?;
    if let Err(error) = except(watch_processes(runner).await)? {
        tracing::error!("Recovered watcher setup error: {}", error.text());
    }
    Ok(())
}

/// Watches the programs that the last gateway started and that still run.
async fn watch_processes(runner: &Live<'_>) -> Step<()> {
    let processes = runner.other(PROCESSES);
    let waiting = processes.part("pending_watchers").await?;
    processes.set("pending_watchers", json!([])).await?;
    for (index, watcher) in things(&waiting).await?.into_iter().enumerate() {
        let id: Value = watcher.call("get", ["session_id"]).await?;
        let id = to_text(&id).unwrap_or_else(|| str_of(&id));
        let known = json!({"self": runner, "w": watcher});
        let watch = runner.callback(WATCH_PROCESS, known, &[]).await?;
        let args = (watch, format!("process_watcher:{id}"));
        runner
            .later_named("_spawn_supervised", args, json!({"restart": false}))
            .await?;
        tracing::info!("Resumed watcher for recovered process {id}");
        if index % 100 == 99 {
            runner.function::<Value>(SLEEP, [0]).await?;
        }
    }
    Ok(())
}
