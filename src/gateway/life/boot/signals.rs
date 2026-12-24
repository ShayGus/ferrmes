//! What the gateway does when a signal asks it to stop.

use serde_json::{Value, json};

use super::best;
use crate::gateway::{
    commands::step::{Step, is_a},
    life::homes::{AnyPath, as_path},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

const HANDLER: &str = "gateway.run_bootstrap:_start_gateway_make_shutdown_signal_handler.<locals>.shutdown_signal_handler";
const FORENSICS: &str = "gateway.shutdown_forensics";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_bootstrap:_start_gateway_make_shutdown_signal_handler",
        |call| async {
            let runner = Live::argument(call, "runner");
            // Two lists of Python, because each signal must see what the one before it found.
            let known = json!({
                "runner": runner, "_signal_initiated_shutdown": runner.given("_signal_initiated_shutdown"),
                "planned_stop_seen": runner.other("builtins:list").part_of("", [[false]]).await?,
                "received_signal": null,
            });
            runner.callback(HANDLER, known, &["received_signal"]).await
        }
    ),
    inner!(HANDLER, |call| async {
        stop(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.run_bootstrap:_start_gateway_install_signal_handlers",
        |call| async {
            let events = Live::argument(call, "loop");
            let threads = "gateway.run_bootstrap:threading";
            let own = events
                .other(&format!("{threads}.current_thread"))
                .part_of("", ())
                .await?;
            let main = events
                .other(&format!("{threads}.main_thread"))
                .part_of("", ())
                .await?;
            if !own.same(&main).await? {
                tracing::info!("Skipping signal handlers (not running in main thread).");
                return Ok(());
            }
            for (signal, handler) in [
                ("SIGINT", "shutdown_signal_handler"),
                ("SIGTERM", "shutdown_signal_handler"),
                ("SIGUSR1", "restart_signal_handler"),
            ] {
                let number = events.other(&format!("signal:{signal}"));
                let handler = events.given(handler);
                let add = if signal == "SIGUSR1" {
                    events
                        .call::<Value>("add_signal_handler", (number, handler))
                        .await
                } else {
                    let args = (&number, handler, &number);
                    events.call::<Value>("add_signal_handler", args).await
                };
                if let Err(error) = add
                    && !is_a(&events, &error, &["builtins:NotImplementedError"]).await?
                {
                    return Err(error);
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
];

/// Finds out who wants the stop, writes it into the log, and starts the end of the gateway.
async fn stop(runner: &Live<'_>) -> Step<()> {
    let signal = runner.given("received_signal").child("").await?;
    let is_marked = async |marker: &str, text: &str| {
        let marker = format!("gateway.status:{marker}");
        let found = best(text, runner.function::<Value>(&marker, ())).await?;
        Ok::<_, HermesError>(found.is_some_and(|found| is_true(&found)))
    };
    let mark = "consume_takeover_marker_for_self";
    let is_takeover = is_marked(mark, "Takeover marker check failed").await?;
    let is_ctrl_c = match &signal {
        Some(signal) => {
            let ctrl_c = runner.other("gateway.run:signal.SIGINT");
            runner.function("operator:eq", (signal, ctrl_c)).await?
        }
        None => false,
    };
    let mark = "consume_planned_stop_marker_for_self";
    let mut is_planned =
        is_ctrl_c || (!is_takeover && is_marked(mark, "Planned stop marker check failed").await?);
    // The mark can be gone when the signal comes, because a watcher looks for it too.
    let seen = runner.given("planned_stop_seen");
    if is_planned {
        seen.put("", 0, true).await?;
    } else if !is_takeover {
        is_planned = seen.value(0).await?;
    }
    let look = format!("{FORENSICS}:snapshot_shutdown_context");
    let look = runner.function::<Value>(&look, [&signal]);
    let context = best("snapshot_shutdown_context failed", look).await?;
    let context = context.filter(|context| !context.is_null());
    let name = context.as_ref().filter(|context| is_true(context));
    let name = name.map(|context| str_of(&context["signal"]));
    let name_or = |usual: &str| match &name {
        Some(name) if !name.is_empty() => name.clone(),
        _ => usual.to_owned(),
    };
    if is_takeover {
        // The next gateway serves this home, so nobody hears that the bot goes away.
        runner.set("_planned_takeover_shutdown", true).await?;
        let name = name_or("SIGTERM");
        tracing::info!("Received {name} as a planned --replace takeover — exiting cleanly");
    } else if is_planned {
        let name = name_or("SIGTERM/SIGINT");
        tracing::info!("Received {name} as a planned gateway stop — exiting cleanly");
    } else {
        // Nobody asked for this stop. The end of the program says so, and its service starts it again.
        runner.set("_signal_initiated_shutdown", true).await?;
        runner
            .given("_signal_initiated_shutdown")
            .put("", 0, true)
            .await?;
        let name = name_or("SIGTERM/SIGINT");
        tracing::info!("Received {name} — initiating shutdown");
    }
    if let Some(context) = context {
        let text = format!("{FORENSICS}:format_context_for_log");
        let text = runner.function::<Value>(&text, [&context]);
        if let Some(text) = best("format_context_for_log failed", text).await? {
            tracing::warn!("Shutdown context: {}", str_of(&text));
        }
        // This can take seconds, so another program does it. It ends also when the gateway is gone.
        let look = async {
            let AnyPath(home) = runner.other("gateway.run:_hermes_home").field("").await?;
            let file = as_path(home.join("logs/gateway-shutdown-diag.log"));
            runner
                .other(&format!("{FORENSICS}:spawn_async_diagnostic"))
                .call_named::<Value>(
                    "",
                    (file, &context["signal"]),
                    json!({"timeout_seconds": 5.0}),
                )
                .await
        };
        best("spawn_async_diagnostic failed", look).await?;
    }
    if !is_takeover {
        // launchd gives only this kind of stop a limit, and the end of the gateway must stay below it.
        runner.set("_stop_requested_by_signal", true).await?;
    }
    let work = runner.later("stop", ()).await?;
    runner
        .other("gateway.run:asyncio.create_task")
        .later("", [work])
        .await?;
    Ok(())
}
