//! What works beside the chat apps for the whole life of the gateway: its watchers, the list of the chats, and the
//! report to the owner of the machine.

use serde_json::{Value, json};

use super::{TO_THREAD, log, method, objects::values, quiet, word_of};
use crate::gateway::{
    commands::step::{Step, except},
    life::homes::AnyPath,
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Items},
};

const DOWNGRADE: &str =
    "gateway.run_startup:GatewayStartupMixin._start_spawn_background_watchers.<locals>.<lambda>";
const DOWNGRADE_WATCHER: &str = "gateway.runtime_downgrade_exit:runtime_downgrade_watcher";
const REPORT: &str =
    "gateway.run_startup:GatewayStartupMixin._start_status_report_watcher.<locals>.<lambda>";
const REPORTER: &str = "_status_reporter";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_post_connect_services",
        |runner, connected_count: i64| async { start_services(runner, connected_count).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_spawn_background_watchers",
        |runner| async {
            watch(runner, "_PRE_RECONNECT_WATCHERS").await?;
            let waiting = runner.part("_failed_platforms").await?;
            let mut names = Vec::new();
            for app in values(&waiting).await? {
                names.push(word_of(runner, &app).await?);
            }
            if !names.is_empty() {
                tracing::info!(
                    "Starting reconnection watcher for {} failed platform(s): {}",
                    names.len(),
                    names.join(", ")
                );
            }
            runner.make("_spawn_reconnect_watcher", ()).await?;
            watch(runner, "_POST_RECONNECT_WATCHERS").await?;
            let look = runner
                .callback(DOWNGRADE, json!({"self": runner}), &[])
                .await?;
            spawn(runner, look, "runtime_downgrade_watcher").await?;
            // The packages of the gateway can get a new version. It starts again with them when nobody works.
            let look = "gateway.dependency_generation_exit:arm_dependency_generation_watcher";
            runner.function::<Value>(look, [runner]).await?;
            let has_no_owner: Value = runner
                .function("hermes_cli.pool_claim:is_pool_unclaimed", ())
                .await?;
            if !is_true(&has_no_owner) {
                runner.call::<Value>("_start_owner_watchers", ()).await?;
            }
            let look = runner.child("_drain_control_watcher").await?;
            spawn(runner, look, "drain_control_watcher").await
        }
    ),
    flow!(DOWNGRADE, |call| async {
        let runner = Live::argument(call, "self");
        runner.function::<Value>(DOWNGRADE_WATCHER, [&runner]).await
    }),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_owner_watchers",
        |runner| async {
            let sleep = async {
                if is_true(&runner.call("_scale_to_zero_should_arm", ()).await?) {
                    let limit = "_scale_to_zero_idle_timeout_seconds";
                    let limit: f64 = runner.call(limit, ()).await?;
                    tracing::info!(
                        "scale-to-zero: armed (idle timeout {limit:.0}s) — watching for idle"
                    );
                    let look = runner.child("_scale_to_zero_watcher").await?;
                    return spawn(runner, look, "scale_to_zero_watcher").await;
                }
                runner
                    .call::<Value>("_log_scale_to_zero_not_armed_reason", ())
                    .await?;
                Ok(())
            };
            let text = "scale-to-zero: arm check failed at startup";
            quiet(runner, "debug", text, sleep).await?;
            runner
                .call::<Value>("_start_status_report_watcher", ())
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._start_status_report_watcher",
        |runner| async {
            let name = runner.other("gateway.status_report.target:STATUS_REPORT_URL_ENV");
            let address: Option<String> = runner
                .function("gateway.run_startup:os.environ.get", [name])
                .await?;
            if address.is_none_or(|address| crate::gateway::python::strip(&address).is_empty()) {
                return Ok(());
            }
            let start = "gateway.status_report.reporter:status_reporter_from_launch_env";
            let reporter = runner.made_by(start, ()).await?;
            runner.set(REPORTER, &reporter).await?;
            let Some(reporter) = reporter else {
                return Ok(());
            };
            let interval = runner.other("gateway.status_report.reporter:INTERVAL_S");
            let interval: f64 = interval.field("").await?;
            tracing::info!(
                "status report: on, reporting gateway status about every {interval:.0}s"
            );
            let known = json!({"self": runner, "reporter": reporter});
            let look = runner.callback(REPORT, known, &[]).await?;
            spawn(runner, look, "status_report_watcher").await
        }
    ),
    flow!(REPORT, |call| async {
        let runner = Live::argument(call, "self");
        // The reporter asks this for its whole life, so Python answers alone.
        let ask = runner.other("builtins:getattr");
        let is_running = runner
            .other("functools:partial")
            .part_of("", (ask, &runner, "_running"))
            .await?;
        runner
            .given("reporter")
            .call::<Value>("run", [is_running])
            .await
    }),
    method!(
        "gateway.run_startup:GatewayStartupMixin._suspend_after_status_goodbye",
        |runner, args: Items<Value>| async {
            let reporter = runner.child(REPORTER).await?;
            if let Some(reporter) = &reporter {
                let text = "status report: goodbye not started";
                let goodbye = reporter.call::<Value>("goodbye", ());
                quiet(runner, "debug", text, goodbye).await?;
            }
            let mut work = vec![json!(runner.given("lever"))];
            work.extend(args.0);
            let is_accepted: Value = runner.function(TO_THREAD, work).await?;
            if let Some(reporter) = reporter.filter(|_| !is_true(&is_accepted)) {
                reporter.call::<Value>("awake", ()).await?;
            }
            Ok::<_, HermesError>(is_accepted)
        }
    ),
];

/// Starts a watcher. The gateway starts it again when it breaks.
async fn spawn(runner: &Live<'_>, look: Option<Live<'_>>, name: &str) -> Step<()> {
    runner.later("_spawn_supervised", (look, name)).await?;
    Ok(())
}

/// Starts the watchers whose names are in this field.
async fn watch(runner: &Live<'_>, field: &str) -> Step<()> {
    let names: Items<String> = runner.field(field).await?;
    for name in names.0 {
        let look = runner.child(&name).await?;
        spawn(runner, look, name.strip_prefix('_').unwrap_or(&name)).await?;
    }
    Ok(())
}

async fn start_services(runner: &Live<'_>, connected: i64) -> Step<()> {
    let rooms = except(runner.make("_ensure_hosted_room_worker", ()).await)?;
    if let Err(error) = rooms {
        let text = "Group Chat worker failed to start; mutating Group Chat commands will fail closed until \
                    supervision recovers it";
        log(runner, "error", text, &error).await?;
    }
    let look = runner.child("_hosted_room_worker_watcher").await?;
    spawn(runner, look, "hosted_room_worker").await?;
    runner
        .call::<Value>("_start_loop_heartbeat_task", ())
        .await?;
    // The first look can find nothing, and the next one can.
    runner.later("_start_heartbeat_poller", ()).await?;
    let restore = "gateway.run_heartbeat_restore:restore_heartbeat_watches";
    runner.function::<Value>(restore, [runner]).await?;
    let hooks = runner.part("hooks.loaded_hooks").await?.length().await?;
    if hooks > 0 {
        tracing::info!("{hooks} hook(s) loaded");
    }
    let apps = runner.part("adapters").await?;
    let mut names = Vec::new();
    for app in values(&apps).await? {
        names.push(word_of(runner, &app).await?);
    }
    runner
        .call::<Value>(
            "hooks.emit",
            ("gateway:startup", json!({"platforms": names})),
        )
        .await?;
    if connected > 0 {
        tracing::info!("Gateway running with {connected} platform(s)");
    }
    // The agent finds a chat by its name with this list.
    let list = async {
        let build = "gateway.channel_directory:build_channel_directory";
        let list: Value = runner.function(build, [&apps]).await?;
        let apps = list.get("platforms").and_then(Value::as_object);
        let apps = apps.into_iter().flat_map(serde_json::Map::values);
        Ok(apps
            .filter_map(Value::as_array)
            .map(Vec::len)
            .sum::<usize>())
    };
    match except(list.await)? {
        Ok(count) => tracing::info!("Channel directory built: {count} target(s)"),
        Err(error) => tracing::warn!("Channel directory build failed: {}", error.text()),
    }
    // An update can still run. The user hears about its end.
    let is_told: Value = runner.call("_send_update_notification", ()).await?;
    let AnyPath(home) = runner.other("gateway.run:_hermes_home").field("").await?;
    let marks = [".update_pending.json", ".update_pending.claimed.json"];
    if !is_true(&is_told) && marks.iter().any(|mark| home.join(mark).exists()) {
        runner
            .later("_schedule_update_notification_watch", ())
            .await?;
    }
    Ok(())
}
