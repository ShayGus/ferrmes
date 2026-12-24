//! A cloud can start a gateway before it has a user. The user comes later, with one request that has the secret of
//! the gateway. That request writes the login and the settings, and the gateway goes on without a restart. When a step
//! fails, this gateway never gets another user: it ends.

use std::{fs::OpenOptions, io, os::unix::fs::OpenOptionsExt, path::Path};

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    profiles::secrets::is_same,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Bytes, HermesPath, is_true},
    },
    turn::tools::{in_worker, inside, some, tell},
};

/// The name in the module of Hermes that takes the request.
macro_rules! http {
    ($name:literal) => {
        concat!("gateway.pool_claim.http:", $name)
    };
}
/// The name in the module that makes the gateway use the new settings.
macro_rules! apply {
    ($name:literal) => {
        concat!("gateway.pool_claim.apply:", $name)
    };
}

const PROVISION: &str = "gateway.pool_claim.apply:_connect_relay.<locals>._provision";
const LARGEST_REQUEST: usize = 1024 * 1024;
/// The seconds in which the gateway must use the new settings.
const LONGEST: f64 = 12.0;
/// These arguments stay in Python.
const KEPT: &[&str] = &["body", "receive", "runner", "scope"];

pub(super) const RULES: &[Rule] = &[
    flow!(http!("claim_pool_instance"), |call| async {
        take(&Live::argument(call, "runner")).await
    })
    .keeps(KEPT),
    flow!(http!("_persist"), |call| async {
        save(&Live::argument(call, "body")).await
    })
    .keeps(KEPT),
    flow!(apply!("apply_claim"), |call| async {
        go_on(&Live::argument(call, "runner")).await
    })
    .keeps(KEPT),
    flow!(apply!("_swap_cron_scheduler"), |call| async {
        change_clock(&Live::argument(call, "runner")).await
    })
    .keeps(KEPT),
    flow!(apply!("_connect_relay"), |call| async {
        // A gateway without a user has no login for the relay, so its start left these steps out.
        let run = Live::argument(call, "runner");
        let provision = must(run.callback(PROVISION, json!({}), &[]).await?)?;
        in_worker::<()>(&provision, "__call__", ()).await?;
        tell(&run, "_on_relay_provisioned", ()).await?;
        let named = json!({"reason": "pool-claim"});
        run.call_named::<()>("reconcile_profile_platforms", [Value::Null], named)
            .await?;
        tell(&run, "_start_relay_provision_retry", ()).await
    })
    .keeps(KEPT),
    inner!(PROVISION, |call| async {
        let near = Live::name(call, "gateway.relay:self_provision_relay");
        tell(&near, "", ()).await?;
        let is_there: Value = near
            .function("gateway.relay:register_relay_adapter", ())
            .await?;
        if is_true(&is_there) {
            tell(&near.other("gateway.relay:send_relay_policy"), "", ()).await?;
        }
        Ok(())
    }),
];

/// An answer to the request, with a line for a person.
async fn refuse<'a>(near: &Live<'a>, status: u16, detail: &str) -> Done<Live<'a>> {
    let answer = near.other(http!("JSONResponse"));
    let named = json!({"status_code": status});
    answer
        .part_of_named("", [json!({"detail": detail})], named)
        .await
}

async fn take<'a>(run: &Live<'a>) -> Done<Live<'a>> {
    let scope = run.given("scope");
    let method: Value = scope.call("__getitem__", ["method"]).await?;
    let secret = run
        .function::<Option<String>>(http!("available_claim_secret"), ())
        .await?;
    let secret = secret.filter(|secret| !secret.is_empty());
    let state: Value = run.call("webapp_status.get", ["state"]).await?;
    let Some(secret) = secret.filter(|_| method == "POST" && state == "serving") else {
        return refuse(run, 404, "Not Found").await;
    };
    let heads = run.other(http!("Headers"));
    let heads = heads.part_of_named("", (), json!({"scope": scope})).await?;
    let given: Vec<String> = heads.call("getlist", ["authorization"]).await?;
    let wanted = format!("Bearer {secret}");
    if !matches!(&given[..], [given] if is_same(given.as_bytes(), wanted.as_bytes())) {
        return refuse(run, 401, "A valid pool claim secret is required.").await;
    }
    let read = run.other(http!("_read_bounded_http_body"));
    let read = read
        .part_of("", (scope, run.given("receive"), LARGEST_REQUEST))
        .await?;
    let Some(raw) = read.value::<Option<Bytes>>(0).await? else {
        return refuse(run, 413, "Invalid claim size.").await;
    };
    let body = run.other(http!("PoolClaimBody"));
    let body = match body.part_of("model_validate_json", [raw]).await {
        // The answer never has a part of the login.
        Err(error) if is_a(run, &error, &[http!("ValidationError")]).await? => {
            return refuse(run, 422, "Invalid claim.").await;
        }
        body => body?,
    };
    let work = async {
        let save = run.other(http!("_persist"));
        if let Some(refusal) = in_worker::<Option<String>>(&save, "__call__", [body]).await? {
            return Ok(Some(refusal));
        }
        let apply = run.other(http!("apply_claim"));
        let limit = run.other("asyncio:timeout");
        limit.within("", [LONGEST], tell(&apply, "", [run])).await?;
        Done::Ok(None)
    };
    let error = match work.await {
        Ok(Some(refusal)) => return refuse(run, 409, &refusal).await,
        Ok(None) => {
            let answer = run.other(http!("JSONResponse"));
            return answer.part_of("", [json!({"ok": true})]).await;
        }
        Err(error) => error,
    };
    tell(
        run,
        "_request_clean_exit",
        ["Pool claim failed; retire this slot"],
    )
    .await?;
    // Settings that cannot be read end other programs of Hermes, but here they are an answer.
    if error.class_name() == "CancelledError" {
        return Err(error);
    }
    tracing::warn!("Pool claim failed: {}", error.class_name());
    refuse(run, 502, "The gateway did not apply the claim.").await
}

/// The settings of the request that this gateway may not change.
async fn locked(body: &Live<'_>, env: &Dictionary) -> Done<Vec<String>> {
    let mut locked = Vec::new();
    for (key, _) in &env.0 {
        let refusal: Value = body
            .function(http!("env_write_refusal"), (key, "set"))
            .await?;
        if is_true(&refusal) {
            locked.extend(key.as_str().map(str::to_owned));
        }
    }
    let config = body.part("config").await?;
    if !config.is_true().await? {
        return Ok(locked);
    }
    let is_managed: Value = body.function(http!("is_managed"), ()).await?;
    let scope = body.other(http!("managed_scope"));
    let pins: Vec<String> = {
        let pins = scope.part_of("managed_config_keys", ()).await?;
        body.function("builtins:list", [pins]).await?
    };
    if is_true(&is_managed) {
        locked.push("config.yaml".to_owned());
        return Ok(locked);
    }
    let keys = scope.part_of("_flatten_keys", [config]).await?;
    let mut keys: Vec<String> = body.function("builtins:list", [keys]).await?;
    // A pin counts for its own setting, for all settings in it, and for each one around it.
    let is_in = |one: &str, other: &str| format!("{one}.").starts_with(&format!("{other}."));
    keys.retain(|key| pins.iter().any(|pin| is_in(key, pin) || is_in(pin, key)));
    keys.sort();
    locked.extend(keys);
    Ok(locked)
}

/// Makes the file that only the first request can make.
fn reserve(path: &Path) -> io::Result<()> {
    let mut new = OpenOptions::new();
    new.write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map(drop)
}

/// Writes the login and the settings. The refusal comes before the first write.
async fn save(body: &Live<'_>) -> Done<Option<String>> {
    // The values can be secrets, so they stay in Python.
    let keys: Vec<Value> = body
        .function("builtins:list", [inside(body, "env")])
        .await?;
    let env = Dictionary(keys.into_iter().map(|key| (key, Value::Null)).collect());
    let locked = locked(body, &env).await?;
    if !locked.is_empty() {
        let names = locked.join(", ");
        return Ok(Some(format!("Locked settings cannot be claimed: {names}")));
    }
    let started: HermesPath = body.function(http!("claim_started"), ()).await?;
    match reserve(&started.path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Ok(Some("This instance has already been claimed.".to_owned()));
        }
        done => done.map_err(|error| HermesError::os(&error))?,
    }
    if let Some(login) = body.child("auth_json").await? {
        let write = body.other("hermes_cli.auth:_save_auth_store");
        let lock = body.other("hermes_cli.auth:_auth_store_lock");
        lock.within("", (), tell(&write, "", [login])).await?;
    }
    for (key, _) in &env.0 {
        let value = made("operator:getitem", &(inside(body, "env"), key));
        tell(&body.other(http!("save_env_value")), "", (key, value)).await?;
    }
    if body.part("config").await?.is_true().await? {
        let lock = body.other(http!("CONFIG_MUTATION_LOCK"));
        let write = async {
            let now = made(http!("require_readable_config_before_write"), &NONE);
            let all = made(http!("_deep_merge"), &(now, inside(body, "config")));
            tell(&body.other(http!("save_config")), "", [all]).await
        };
        lock.hold("", write).await?;
    }
    if let Some(soul) = body.child("soul").await? {
        let home: HermesPath = body.function(http!("get_process_hermes_home"), ()).await?;
        let path = HermesPath {
            path: home.path.join("SOUL.md"),
        };
        tell(&body.other("utils:atomic_write_text"), "", (path, soul)).await?;
    }
    Ok(None)
}

/// Makes the running gateway as if it had started with this user.
async fn go_on(run: &Live<'_>) -> Done<()> {
    let load = run.other("gateway.run:_reload_runtime_env_preserving_config_authority");
    in_worker::<()>(&load, "__call__", ()).await?;
    tell(&run.other(apply!("_swap_cron_scheduler")), "", [run]).await?;
    tell(run, "_start_owner_watchers", ()).await?;
    let marker: HermesPath = run
        .function("hermes_cli.pool_claim:claim_marker", ())
        .await?;
    reserve(&marker.path).map_err(|error| HermesError::os(&error))?;
    let find = run.other("hermes_cli.cloud_agents.machines:start_discovery");
    tell(&find, "", ["cloud-list-after-claim"]).await?;
    let connect = run.other(apply!("_connect_relay")).later("", [run]).await?;
    let named = json!({"name": "pool-claim-relay"});
    let task = run
        .other("asyncio:create_task")
        .later_named("", [connect], named)
        .await?;
    tell(run, "_retain_background_task", [task]).await
}

/// The scheduler of the cloud needs a login, so such a gateway starts with its own clock. The two never run at the
/// same time.
async fn change_clock(run: &Live<'_>) -> Done<()> {
    let homes = run.other("gateway.run:_cron_tick_profile_homes");
    let homes = homes.make("", [run.part("config").await?]).await?;
    let find = run.other("cron.scheduler_provider:effective_cron_scheduler");
    let find = find.part_of_named("", (), json!({"ticked": homes}));
    let scope = run.other("tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed");
    let new = scope.within("", (), find).await?;
    let Some(thread) = run.child("_cron_thread").await? else {
        return Ok(());
    };
    let name: Value = new.field("name").await?;
    if run.field::<Value>("_cron_provider.name").await? == name {
        return Ok(());
    }
    tell(run, "_cron_ticker_stop.set", ()).await?;
    let wait = run.other("gateway.run:_await_thread_exit");
    let has_ended: Value = wait
        .call_named("", [thread], json!({"timeout": 5.0}))
        .await?;
    if some(&has_ended).is_none() {
        let text = "the built-in cron ticker did not stop";
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    run.set("_cron_provider", &new).await?;
    let stop = run.other("threading:Event").part_of("", ()).await?;
    run.set("_cron_ticker_stop", &stop).await?;
    let start = run.other("gateway.run_bootstrap:_start_cron_ticker");
    let thread = start.make("", (run, new, stop, homes)).await?;
    run.set("_cron_thread", thread).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gateway_has_only_one_user() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("claimed");
        assert!(reserve(&path).is_ok());
        assert_eq!(
            reserve(&path).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
    }
}
