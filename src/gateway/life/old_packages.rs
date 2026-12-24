//! The new start of an idle gateway after the Python packages of Hermes changed. It is
//! `gateway/dependency_generation_exit.py` of Hermes.
//!
//! Each change makes a new folder of packages, and the gateway keeps the one that it started with. The old folder can
//! only go away when the gateway does. This watch runs only in a container whose program `s6` starts the gateway again.

use serde_json::{Value, json};

use super::{
    objects::{is_on, things},
    old_code::{LOOKS, stop_aside},
};
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::HermesPath},
};

const MODULE: &str = "gateway.dependency_generation_exit";
const SLOT: &str = "$env:HERMES_S6_SUPERVISED_CHILD";
const WATCH: &str =
    "gateway.dependency_generation_exit:arm_dependency_generation_watcher.<locals>.<lambda>";
const WATCHER: &str = "gateway.dependency_generation_exit:dependency_generation_watcher";
const TO_THREAD: &str = "gateway.dependency_generation_exit:asyncio.to_thread";
const SLEEP: &str = "gateway.dependency_generation_exit:asyncio.sleep";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.dependency_generation_exit:_cron_running",
        |call| async {
            let jobs = Live::name(call, "cron.scheduler:get_running_job_ids");
            let is_busy = jobs.part_of("", ()).await?.is_true().await?;
            Ok::<_, HermesError>(is_busy.then_some("cron job running"))
        }
    ),
    flow!(
        "gateway.dependency_generation_exit:_dashboard_mount_busy",
        |call| async { website_work(&Live::name(call, "sys:modules")).await }
    ),
    flow!(
        "gateway.dependency_generation_exit:_approval_pending",
        |call| async {
            let count = Live::name(call, "approval.gate:pending_gateway_approval_count");
            let is_busy = is_true(&count.call("", ()).await?);
            Ok::<_, HermesError>(is_busy.then_some("approval pending"))
        }
    ),
    flow!(
        "gateway.dependency_generation_exit:restart_blocker",
        |call| async {
            let runner = Live::argument(call, "runner");
            match except(work_of(&runner).await)? {
                Ok(work) => Ok(work),
                Err(error) => {
                    let text = "dependency-generation restart probe failed; staying up";
                    log_error(&runner, MODULE, "debug", text, &error).await?;
                    let class = error.class_name();
                    Ok::<_, HermesError>(Some(format!("probe failed ({class})")))
                }
            }
        }
    ),
    flow!(
        "gateway.dependency_generation_exit:_begin_restart",
        |call, reason: String| async {
            let runner = Live::argument(call, "runner");
            // No new work from here on. Nothing waits between the last look and this line.
            runner.set("_draining", true).await?;
            let about = json!({"state": "draining", "capabilities": []});
            runner
                .part("session_runtime_descriptor")
                .await?
                .call_named::<Value>("update", (), about)
                .await?;
            runner.set("_exit_reason", &reason).await?;
            tracing::warn!("Restarting: {reason}");
            stop_aside(&runner, "_dependency_generation_stop").await
        }
    ),
    flow!(WATCHER, |call,
                    project_root: Option<HermesPath>,
                    poll_s: Value,
                    max_polls: Option<u32>| async {
        let runner = Live::argument(call, "runner");
        let root = match project_root {
            Some(root) => root,
            None => HermesPath {
                path: runner
                    .function("hermes_cli._startup_fast:project_root_str", ())
                    .await?,
            },
        };
        let (why, work) = (runner.given("reason_fn"), runner.given("blocker_fn"));
        let (mut looks, mut seen, mut waits_for) = (0, 0, Value::Null);
        while is_on(&runner, "_running").await?
            && !is_true(&runner.field("_draining").await?)
            && max_polls.is_none_or(|most| looks < most)
        {
            looks += 1;
            let reason: Value = runner.function(TO_THREAD, (&why, &root)).await?;
            seen = if is_true(&reason) { seen + 1 } else { 0 };
            if seen >= LOOKS {
                // The slow looks run aside. The quick ones run once more, just before the end.
                let mut found: Value = runner.function(TO_THREAD, (&work, &runner)).await?;
                if !is_true(&found) {
                    found = work.call("", [&runner]).await?;
                }
                if found.is_null() {
                    // An update can have started in the meantime, and then the packages are its own.
                    if !why.call::<Value>("", [&root]).await?.is_null() {
                        let reason = format!("Gateway: {}", str_of(&reason));
                        let begin = "gateway.dependency_generation_exit:_begin_restart";
                        return runner.function::<Value>(begin, (&runner, reason)).await;
                    }
                    seen = 0;
                } else if found != waits_for {
                    let found = str_of(&found);
                    tracing::info!(
                        "Gateway restart for a new dependency generation waits: {found}"
                    );
                }
                waits_for = found;
            }
            runner.function::<Value>(SLEEP, [&poll_s]).await?;
        }
        Ok::<_, HermesError>(Value::Null)
    }),
    flow!(
        "gateway.dependency_generation_exit:arm_dependency_generation_watcher",
        &[SLOT],
        |call| async {
            let slot = call.need::<Option<String>>(SLOT).flatten();
            let slot = slot.unwrap_or_default();
            let slot = strip(&slot).to_lowercase();
            if !["1", "true", "yes", "on"].contains(&&*slot) {
                return Ok(false);
            }
            let runner = Live::argument(call, "runner");
            let watch = runner
                .callback(WATCH, json!({"runner": runner}), &[])
                .await?;
            runner
                .call::<Value>(
                    "_spawn_supervised",
                    (watch, "dependency_generation_watcher"),
                )
                .await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(WATCH, |call| async {
        let runner = Live::argument(call, "runner");
        runner.function::<Value>(WATCHER, [&runner]).await
    }),
];

/// The work in the website of this gateway. A gateway that never showed the website has not loaded these modules, and
/// this must not load them.
async fn website_work(modules: &Live<'_>) -> Step<Option<&'static str>> {
    let loaded = async |name: &str| modules.make("get", [name]).await;
    if let Some(module) = loaded("hermes_cli.backend_retirement").await?
        && is_true(&module.call("retirement.active_count", ()).await?)
    {
        return Ok(Some("dashboard work admitted"));
    }
    if let Some(module) = loaded("hermes_cli.web_server_chat").await?
        && is_true(&module.call("PTY_REGISTRY.open_count", ()).await?)
    {
        return Ok(Some("chat terminal open"));
    }
    if let Some(module) = loaded("hermes_cli.web_server").await?
        && let Some(terminals) = module.child("app.state._host_terminal_registries").await?
    {
        for terminal in things(&terminals).await? {
            if is_true(&terminal.call("open_count", ()).await?) {
                return Ok(Some("host terminal open"));
            }
        }
    }
    if let Some(module) = loaded("hermes_cli.web_server_mcp").await?
        && is_true(&module.call("pending_oauth_flow_count", ()).await?)
    {
        return Ok(Some("MCP sign-in in progress"));
    }
    Ok(None)
}

/// What still needs this gateway. `None` means that a new start disturbs nobody.
async fn work_of(runner: &Live<'_>) -> Step<Option<String>> {
    let own = |name: &str| format!("{MODULE}:{name}");
    let count = async |field: &str| -> Step<Value> {
        Ok(runner.known_field(field).await?.unwrap_or_default())
    };
    let is_busy = async |name: &str| -> Step<bool> {
        Ok(is_true(&runner.function(&own(name), [runner]).await?))
    };
    let has_work = async |name: &str| -> Step<bool> { Ok(is_true(&runner.call(name, ()).await?)) };
    let sockets = count("_live_websockets").await?;
    if is_true(&sockets) {
        return Ok(Some(format!("{} WebSocket(s) open", str_of(&sockets))));
    }
    let clients = count("_idle_exit_clients").await?;
    if is_true(&clients) {
        return Ok(Some(format!("{} client(s) attached", str_of(&clients))));
    }
    let found = if is_busy("_attaching").await? {
        "client attaching"
    } else if is_true(&runner.field("_draining").await?)
        || !is_true(&runner.field("_running").await?)
    {
        "already stopping"
    } else if has_work("_active_work_count").await? || has_work("_active_api_worker_count").await? {
        "agent work in flight"
    } else if is_busy("any_buffered_input").await? {
        "message waiting for a turn"
    } else if is_busy("background_units").await?
        || has_work("_scale_to_zero_has_live_background_work").await?
    {
        "background work in flight"
    } else {
        ""
    };
    if !found.is_empty() {
        return Ok(Some(found.to_owned()));
    }
    for look in [
        "_dashboard_mount_busy",
        "_approval_pending",
        "_cron_running",
    ] {
        let found: Option<String> = runner.function(&own(look), ()).await?;
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            return Ok(Some(found));
        }
    }
    for look in ["_ledger_busy", "_profile_start_busy"] {
        let found: Option<String> = runner.function(&own(look), [runner]).await?;
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            return Ok(Some(found));
        }
    }
    let homes: Value = runner.function(&own("_served_homes"), [runner]).await?;
    runner.function(&own("_store_gates_busy"), [homes]).await
}
