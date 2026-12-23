//! What the settings of a profile looked like the last time, so that a change shows, and the hooks that a person allowed
//! since then.

use serde_json::{Map, Value, json};

use super::{TO_THREAD, beside, method, own, path, quiet, says, served_homes};
use crate::gateway::{
    profiles::http::{ask, is_a, made},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const FILE_STATE: &str = "utils:file_cache_version";
const RESULT: &str = "_hook_consent_signatures";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.run_profile_reconcile:_stat_signature",
        &[],
        |call| {
            Box::pin(async move {
                let path = json!(Object::argument("path"));
                Some(Answer::result(state_of(&call, path).await))
            })
        },
    ),
    Rule::flow(
        "gateway.run_profile_reconcile:profile_serve_signature",
        &[],
        |call| Box::pin(async move { Some(Answer::result(signature(&call).await)) }),
    ),
    Rule::flow(
        "gateway.run_profile_reconcile:GatewayProfileReconcileMixin._sync_hooks_on_consent_change",
        &[],
        |call| Box::pin(async move { Some(Answer::result(sync(&call).await)) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.run_profile_reconcile:GatewayProfileReconcileMixin._resync_changed_hook_consent",
        &[],
        |call| Box::pin(async move { Some(Answer::result(sync_changed(&call).await)) }),
    ),
    Rule::flow(
        "gateway.run_profile_reconcile:GatewayProfileReconcileMixin._reconcile_cron_scheduler",
        &[],
        |call| {
            Box::pin(async move {
                let work = "gateway.run_bootstrap:fall_back_to_builtin_cron";
                let work = ask::<Value>(&call, work, json!([Object::argument("self")]));
                let done = quiet(work, |error| {
                    let kind = error.class_name();
                    tracing::warn!(
                        "cron scheduler fallback check failed; retrying next rescan: {kind}"
                    );
                });
                Some(Answer::result(done.await.map(|_| Value::Null)))
            })
        },
    )
    .in_step(),
];

/// The state of a file. It has the hash of the content, because it is compared a long time later. There is none for a
/// file that cannot be read.
async fn state_of(call: &Call, path: Value) -> Result<Value, HermesError> {
    let state = Live::name(call, FILE_STATE);
    let state = state.call_named("", [path], json!({"always_digest": true}));
    match state.await {
        Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => Ok(Value::Null),
        state => state,
    }
}

/// The state of the settings of a profile: `config.yaml`, or what the server for settings says, and `.env`.
async fn signature(call: &Call) -> Result<Value, HermesError> {
    let home = json!(Object::argument("home"));
    let settings = beside(&home, "config.yaml");
    let is_file = "hermes_cli.config_backend:supports_file_tooling";
    let Truth(is_file) = ask(call, is_file, json!([])).await?;
    let read = if is_file {
        "gateway.run_profile_reconcile:_stat_signature"
    } else {
        "hermes_cli.config_backend:config_version_or_none"
    };
    let settings = ask::<Value>(call, read, json!([settings])).await?;
    let secrets = state_of(call, beside(&home, ".env")).await?;
    Ok(json!(Tuple {
        items: (settings, secrets)
    }))
}

/// Looks at the hooks of the first profile and of each served one. Only the hooks change, no bot and no chat.
async fn sync(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let first: Value = ask(call, "hermes_constants:get_process_hermes_home", json!([])).await?;
    let mut all = vec![path(first)];
    all.extend(served_homes(&own).await?.values().map(path));
    let all = made("builtins:set", json!([all]));
    let seen: Option<Value> = own.field(RESULT).await?;
    let seen = seen.unwrap_or_else(|| json!({}));
    let check = json!([method("_resync_changed_hook_consent"), all, seen]);
    let done: Value = ask(call, TO_THREAD, check).await?;
    own.set(RESULT, done).await?;
    Ok(Value::Null)
}

/// The result has the state of each home whose hooks are up to date. A home that failed is not in it, so the next check
/// tries it again.
async fn sync_changed(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let resolved = json!([
        Object::name("pathlib:Path.resolve"),
        Object::argument("homes")
    ]);
    let resolved = made("builtins:map", resolved);
    let all: Vec<Value> = ask(call, "builtins:list", json!([resolved])).await?;
    let seen: Map<String, Value> = call.get("seen").unwrap_or_default();
    let allowed: String = ask(
        call,
        "builtins:str",
        json!([Object::name("agent.shell_hooks:ALLOWLIST_FILENAME")]),
    )
    .await?;
    let mut done = Map::new();
    for home in all {
        let name: String = ask(call, "builtins:str", json!([home])).await?;
        let state = "gateway.run_profile_reconcile:_stat_signature";
        let state = |file: &str| ask::<Value>(call, state, json!([beside(&home, file)]));
        let state = json!(Tuple {
            items: (state(&allowed).await?, state("config.yaml").await?)
        });
        if seen.get(&name) == Some(&state) {
            done.insert(name, state);
            continue;
        }
        let load = Object::name("gateway.run:_load_gateway_config");
        let load = made(
            "functools:partial",
            json!([load, beside(&home, "config.yaml")]),
        );
        let sync = ask::<Value>(call, "agent.shell_hooks:sync_from_config", json!([load]));
        let synced = if says(&own, "_multiplex_on").await? {
            let scope = Live::name(call, "gateway.run:_profile_runtime_scope");
            scope.within("", [&home], sync).await
        } else {
            let scope = Live::name(call, "gateway.run_turn:GatewayTurnMixin");
            scope.within("_standalone_launch_scope", (), sync).await
        };
        match synced {
            Ok(_) => {
                done.insert(name, state);
            }
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                let kind = error.class_name();
                tracing::warn!("shell-hook re-sync failed for {name}; retrying next cycle: {kind}");
            }
        }
    }
    Ok(Value::Object(done))
}
