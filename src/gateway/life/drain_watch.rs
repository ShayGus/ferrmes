//! The gateway takes no new work while the file of [`super::drain`] is there. It is the part "external drain" of
//! `gateway/run_shutdown.py` of Hermes. The gateway does not end, and it works again when the file is gone.

use serde_json::Value;

use super::objects::is_on;
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const ACTIVE: &str = "_external_drain_active";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    method!(
        "GatewayShutdownMixin._enter_external_drain",
        |runner| async {
            if is_on(runner, ACTIVE).await? {
                return Ok(());
            }
            runner.set(ACTIVE, true).await?;
            let count: i64 = runner.call("_active_work_count", ()).await?;
            tracing::info!(
                "External drain ENGAGED (.drain_request.json present) — refusing new turns; {count} in-flight turn(s) \
             will finish. Process stays up."
            );
            show(runner, "draining".into()).await
        }
    ),
    method!(
        "GatewayShutdownMixin._exit_external_drain",
        |runner| async {
            if !is_on(runner, ACTIVE).await? {
                return Ok(());
            }
            runner.set(ACTIVE, false).await?;
            if is_on(runner, "_draining").await? || !is_on(runner, "_running").await? {
                tracing::info!(
                    "External drain marker cleared during shutdown — not reverting to running (shutdown takes precedence)."
                );
                return Ok(());
            }
            let state: Value = runner.call("_serving_state", ()).await?;
            let name = str_of(&state);
            tracing::info!(
                "External drain RELEASED (.drain_request.json removed) — re-accepting new turns; gateway_state -> {name}."
            );
            show(runner, state).await
        }
    ),
    method!(
        "GatewayShutdownMixin._drain_control_watcher",
        |runner, interval: Value| async {
            while is_on(runner, "_running").await? {
                if let Err(error) = except(look(runner).await)? {
                    let text = format!("Drain-control watcher tick error: {}", error.text());
                    log_error(runner, "gateway.run_shutdown", "debug", &text, &error).await?;
                }
                let sleep = "gateway.run_shutdown:asyncio.sleep";
                runner.function::<Value>(sleep, [&interval]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

async fn show(runner: &Live<'_>, state: Value) -> Step<()> {
    runner
        .call::<Value>("_update_runtime_status", [state])
        .await?;
    Ok(())
}

async fn look(runner: &Live<'_>) -> Step<()> {
    // The disk can be slow for half a minute, so the look happens beside the event loop.
    let is_asked = [runner.other("gateway.drain_control:drain_requested")];
    let is_asked: Value = runner
        .function("gateway.run_shutdown:asyncio.to_thread", is_asked)
        .await?;
    if !is_true(&is_asked) {
        runner.call::<Value>("_exit_external_drain", ()).await?;
        return Ok(());
    }
    runner.call::<Value>("_enter_external_drain", ()).await?;
    // The one who asked reads the number of open answers. Timed jobs and HTTP count too.
    runner.call::<Value>("_persist_active_agents", ()).await?;
    Ok(())
}
