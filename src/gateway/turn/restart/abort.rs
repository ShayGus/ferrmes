//! A start that ends early, because somebody stops the gateway in that moment.

use serde_json::{Value, json};

use super::super::tools::{attributes, wait_for};
use crate::gateway::{
    access::ask::Done,
    busy::NONE,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::plain,
        values::{Set, is_true},
    },
};

const EVENT: &str = "asyncio:Event";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_common:_csv_or_list_to_set",
        &[],
        |call, raw: Value| {
            let parts: Vec<String> = match &raw {
                Value::Null => Vec::new(),
                Value::Array(parts) => parts.iter().map(str_of).collect(),
                raw => str_of(raw).split(',').map(str::to_owned).collect(),
            };
            let parts = parts.iter().map(|part| strip(part).to_owned());
            let mut items: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
            items.sort_unstable();
            items.dedup();
            Set {
                items,
                is_frozen: false,
            }
        }
    ),
    turn!("gateway.run_common:startup_should_abort", |call| async {
        must_stop(&Live::argument(call, "runner")).await
    }),
    turn!(
        "gateway.run_common:abort_startup_if_shutdown_requested",
        |call, check: bool| async {
            let run = Live::argument(call, "runner");
            let decide = "gateway.run_common:startup_should_abort";
            if check && !run.other(decide).says("", [&run]).await? {
                return Ok(false);
            }
            if let Some(stop) = run.child("_stop_task").await? {
                // `later`: this step must not wait for its own task.
                let me = run.other("asyncio:current_task").later("", ()).await?;
                let is_me = match me {
                    Some(me) => stop.same(&me).await?,
                    None => false,
                };
                if !is_me {
                    wait_for(&stop).await?;
                    return Ok(true);
                }
            }
            if is_shut(&run).await? {
                return Ok(true);
            }
            let Some(stop) = run.child("stop").await? else {
                return Ok(true);
            };
            if run.function("builtins:callable", [&stop]).await? {
                let names = [
                    "_restart_requested",
                    "_restart_detached",
                    "_restart_via_service",
                ];
                let [restart, detached, service] =
                    attributes(&run, names).await?.map(|value| is_true(&value));
                let how = json!({
                    "restart": restart,
                    "detached_restart": detached,
                    "service_restart": service,
                });
                stop.call_named::<()>("", NONE, how).await?;
            }
            Ok(true)
        }
    ),
];

async fn must_stop(run: &Live<'_>) -> Done<bool> {
    let names = [
        "_stop_task",
        "_restart_requested",
        "_draining",
        "_stop_requested_by_signal",
        "_planned_takeover_shutdown",
    ];
    let [task, flags @ ..] = attributes(run, names).await?;
    Ok(!task.is_null() || flags.iter().any(is_true) || is_shut(run).await?)
}

/// Whether the gateway already ended its work.
async fn is_shut(run: &Live<'_>) -> Done<bool> {
    let Some(event) = run.child("_shutdown_event").await? else {
        return Ok(false);
    };
    Ok(event.is_one_of(&[EVENT]).await? && event.says("is_set", ()).await?)
}
