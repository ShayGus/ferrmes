//! A gateway that serves only chats in the terminal and in the browser, with no chat apps and no timed jobs. It is
//! `gateway/run_sessions_only.py` of Hermes.

use serde_json::{Value, json};

use super::homes::{AnyPath, as_path};
use crate::gateway::{
    commands::step::{Step, is_a},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Truth},
    },
};

const MODULE: &str = "gateway.run_sessions_only";
/// Whether this whole program is such a gateway.
const ACTIVE: &str = "gateway.run_sessions_only:_active";
const FIELD: &str = ".runner._sessions_only";
const FLAG: &str = "--sessions-only";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_sessions_only:enable_sessions_only",
        |call| async {
            let runner = Live::argument(call, "runner");
            set_active(&runner, true).await?;
            runner.set("_sessions_only", true).await?;
            tracing::info!(
                "Sessions-only gateway: messaging platforms and the cron ticker stay off (manual Run now still works)"
            );
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_sessions_only:apply_sessions_only",
        |call, sessions_only: Truth| async {
            let runner = Live::argument(call, "runner");
            if sessions_only.0 {
                let enable = "gateway.run_sessions_only:enable_sessions_only";
                runner.function::<Value>(enable, [&runner]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.run_sessions_only:reset_sessions_only",
        |call| async { set_active(&Live::name(call, ACTIVE), false).await }
    ),
    plain!(
        "gateway.run_sessions_only:sessions_only_active",
        &[ACTIVE],
        |call| call.need::<bool>(ACTIVE)?
    ),
    plain!(
        "gateway.run_sessions_only:runner_sessions_only",
        &[FIELD],
        |call| call.maybe::<Value>(FIELD).ok()? == Some(Value::Bool(true))
    ),
    plain!(
        "gateway.run_sessions_only:identity_fields",
        &[ACTIVE],
        |call| {
            if call.need(ACTIVE)? {
                json!({"sessions_only": true})
            } else {
                json!({})
            }
        }
    ),
    flow!(
        "gateway.run_sessions_only:running_gateway_is_sessions_only",
        |call, home: Option<AnyPath>, pid: Value| async {
            let near = Live::name(call, "gateway.status:get_running_pid");
            let file = home.map(|AnyPath(home)| as_path(home.join("gateway.pid")));
            let read = async {
                let pid = if pid.is_null() {
                    near.call("", [&file]).await?
                } else {
                    pid
                };
                if pid.is_null() {
                    return Ok(false);
                }
                let read = near.other("gateway.status:_read_pid_record");
                let record: Value = read.call("", [&file]).await?;
                let args = record.get("argv").and_then(Value::as_array);
                let has_flag = args.is_some_and(|args| args.iter().any(|arg| arg == FLAG));
                Ok(has_flag && record.get("pid") == Some(&pid))
            };
            or_no(&near, read.await).await
        }
    ),
    flow!(
        "gateway.run_sessions_only:owner_is_sessions_only",
        |call, home: AnyPath, expected_pid: Value| async {
            let near = Live::name(call, "gateway.status:get_running_pid");
            let read = async {
                let home = as_path(home.0);
                let root: HermesPath = near
                    .other("hermes_constants:get_default_hermes_root")
                    .call_named("", (), json!({"home": &home}))
                    .await?;
                // The gateway of the main profile serves a profile that has none.
                for owner in [home, root] {
                    let file = as_path(owner.path.join("gateway.pid"));
                    let how = json!({"cleanup_stale": false});
                    let pid: Value = near.call_named("", [file], how).await?;
                    if !pid.is_null() && (expected_pid.is_null() || pid == expected_pid) {
                        let is_one = "gateway.run_sessions_only:running_gateway_is_sessions_only";
                        return near.function(is_one, (owner, pid)).await;
                    }
                }
                Ok(false)
            };
            or_no(&near, read.await).await
        }
    ),
];

async fn set_active(near: &Live<'_>, is_active: bool) -> Step<()> {
    let modules = near.other("sys:modules");
    let module = modules.part_of("__getitem__", [MODULE]).await?;
    module.set("_active", is_active).await
}

/// An owner that cannot be read proves nothing.
async fn or_no(near: &Live<'_>, found: Step<bool>) -> Step<bool> {
    const KNOWN: [&str; 3] = [
        "builtins:OSError",
        "builtins:ValueError",
        "builtins:TypeError",
    ];
    match found {
        Err(error) if is_a(near, &error, &KNOWN).await? => Ok(false),
        found => found,
    }
}
