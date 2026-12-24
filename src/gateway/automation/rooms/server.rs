//! The parts of the older server that its commands for the rooms share: the storage, the service that runs the rooms
//! of this program, and the profile that a command is for.

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, must, variable},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Object, is_true},
    },
    turn::tools::{or_nothing, quiet, some, tell},
};

/// The name in the module of Hermes.
macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.methods_groups:", $name)
    };
}

const KEY: &str = "API_SERVER_KEY";
/// Python gives a new value to these names of the module.
const STORE: &str = "_store";
const STORE_FILE: &str = "_store_db";
const SERVICE: &str = "_service";
/// The storage of the runs, which the older server and the HTTP interface share.
const RUNS: &str = "_run_idempotency_store";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(here!("_active_store"), |call| async {
        let near = Live::name(call, here!("_store_lock"));
        let place = near.other("gateway.hosted_rooms:default_db_path");
        let place: HermesPath = place.call("", ()).await?;
        near.hold("", open(&near, &place)).await
    }),
    flow!(
        here!("stop_hosted_room_service"),
        |call, timeout: f64| async {
            let near = Live::name(call, here!("_service_lock"));
            near.hold("", stop(&near, timeout)).await
        }
    ),
    flow!(here!("get_hosted_room_service"), |call| async {
        let near = Live::name(call, here!("_service_lock"));
        let Some(service) = value_of(&near, SERVICE).await? else {
            return Ok(None);
        };
        let status = service.call::<Dictionary>("runtime.status", ()).await;
        let status = quiet(status)?.unwrap_or_default();
        let is_ready = status.some("running").is_some() && status.some("stopping").is_none();
        Ok(is_ready.then_some(service))
    }),
    flow!(here!("_profile_name"), |call| async {
        own_name(&Live::name(call, here!("_bound_server"))).await
    }),
    flow!(here!("_current_profile"), |call| async {
        let name: Value = Live::name(call, here!("_bound_server"))
            .call("_current_profile_name", ())
            .await?;
        Done::Ok(strip(&or_nothing(&name)).to_owned())
    }),
    flow!(
        here!("_foreign_profile_home"),
        |call, profile: String| async {
            let server = Live::name(call, here!("_bound_server"));
            let home = server.make("_profile_home", [&profile]).await?;
            home.ok_or_else(|| wrong(format!("profile '{profile}' is unavailable")))
        }
    ),
    flow!(
        here!("_requested_profile"),
        |call, params: Dictionary| async {
            requested(&Live::name(call, here!("_bound_server")), &params).await
        }
    ),
    flow!(
        here!("_api_server_key"),
        |call, profile: Option<String>| async {
            let server = Live::name(call, here!("_bound_server"));
            key(&server, profile.filter(|profile| !profile.is_empty())).await
        }
    ),
    flow!(
        here!("_profile_execution_policy"),
        |call, profile: String| async {
            policy(&Live::name(call, here!("_bound_server")), &profile).await
        }
    ),
    flow!(here!("_room_link_run_storage_durable"), |call| async {
        keeps_runs(&Live::name(call, here!("_bound_server"))).await
    }),
    plain!(
        here!("_include_disbanded"),
        &[],
        |_call, params: Dictionary| params.value("include_disbanded") == true
    ),
    plain!(
        here!("_room_error_class"),
        &[],
        |_call, replica_only: bool| Object::name(if replica_only {
            "persistence.gateway.hosted_rooms:ReplicaError"
        } else {
            "persistence.gateway.hosted_rooms:HostedRoomError"
        })
    ),
    flow!(
        here!("_.groups.promote"),
        |call, rid: Value, params: Dictionary| async {
            let store = Live::argument(call, "store");
            if params.value("confirm") != true {
                let text = "promotion requires confirm=true acknowledging the previous authority \
                            can no longer commit";
                return Ok(json!({
                    "jsonrpc": "2.0", "id": rid, "error": {"code": 4118, "message": text},
                }));
            }
            let reason = params.named("reason").cloned();
            let named = json!({
                "placement": "shared", "room_id": params.value("room_id"),
                "reason": reason.unwrap_or_else(|| "authority-unreachable".into()),
            });
            let promote = store.other("gateway.hosted_room_replicas:promote_replica");
            let result: Value = promote.call_named("", [&store], named).await?;
            Ok(json!({"jsonrpc": "2.0", "id": rid, "result": result}))
        }
    )
    .keeps(&["store"]),
];

fn wrong(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ValueError", text.into())
}

/// The module of Python that has the names above.
fn module() -> Value {
    let all = Object::name("sys:modules");
    made("operator:getitem", &(all, "tui_gateway.methods_groups"))
}

async fn value_of<'a>(near: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    near.made_by("builtins:getattr", (module(), name)).await
}

async fn set(near: &Live<'_>, name: &str, value: impl serde::Serialize) -> Done<()> {
    let set = "builtins:setattr";
    near.function::<()>(set, (module(), name, value)).await
}

/// The storage of the home that is active now. Another home has another file.
async fn open<'a>(near: &Live<'a>, place: &HermesPath) -> Done<Live<'a>> {
    let known = value_of(near, STORE).await?;
    if let Some(known) = known {
        let file = made("builtins:getattr", &(module(), STORE_FILE));
        let file: Option<HermesPath> = near.function("copy:copy", [file]).await?;
        if file.as_ref() == Some(place) {
            return Ok(known);
        }
        tell(&known, "close", ()).await?;
    }
    let scope = made("persistence_assembly:profile_scope", &NONE);
    let new = near.other("persistence_assembly:open_persistence");
    let new = new.part_of("", [scope]).await?;
    set(near, STORE, &new).await?;
    set(near, STORE_FILE, place).await?;
    Ok(new)
}

/// Stops the service of this program. The turns that it has already go on.
async fn stop(near: &Live<'_>, seconds: f64) -> Done<Value> {
    let Some(service) = value_of(near, SERVICE).await? else {
        return Ok(true.into());
    };
    let named = json!({"timeout": seconds});
    let is_stopped: Value = service.call_named("stop", (), named).await?;
    if is_true(&is_stopped) {
        set(near, SERVICE, Value::Null).await?;
    }
    Ok(is_stopped)
}

/// The name of the profile of this program.
async fn own_name(near: &Live<'_>) -> Done<String> {
    let name: Option<String> = variable(near, "HERMES_PROFILE").await?;
    let name = name.map(|name| strip(&name).to_owned());
    let name = name.filter(|name| !name.is_empty());
    Ok(name.unwrap_or_else(|| "default".to_owned()))
}

/// Whether the older server is there already.
async fn is_bound(server: &Live<'_>) -> Done<bool> {
    let nothing: bool = server
        .function("operator:is_", (server, Value::Null))
        .await?;
    Ok(!nothing)
}

/// The profile that a command names. Without a name it is the one of this program.
async fn requested(server: &Live<'_>, params: &Dictionary) -> Done<String> {
    let name = or_nothing(&params.value("profile"));
    let name = strip(&name);
    if name.is_empty() {
        return server.function(here!("_profile_name"), ()).await;
    }
    if !is_bound(server).await? {
        return Err(wrong("profile routing is unavailable"));
    }
    if server
        .function::<String>(here!("_current_profile"), ())
        .await?
        != name
    {
        let home = server.other(here!("_foreign_profile_home"));
        tell(&home, "", [name]).await?;
        let shown: Value = server.call("_response_profile_name", [name]).await?;
        if let Some(shown) = some(&shown) {
            return Ok(str_of(shown));
        }
    }
    Ok(name.to_owned())
}

/// The key of the HTTP interface. A command for another profile never gets the key of this one.
async fn key(server: &Live<'_>, profile: Option<String>) -> Done<String> {
    if let Some(profile) = profile
        && is_bound(server).await?
        && server
            .function::<String>(here!("_current_profile"), ())
            .await?
            != profile
    {
        let Some(home) = server.make("_profile_home", [profile]).await? else {
            return Ok(String::new());
        };
        let keys = server.other("agent.secret_scope:build_profile_secret_scope");
        let key: Value = keys.part_of("", [home]).await?.call("get", [KEY]).await?;
        return Ok(strip(&or_nothing(&key)).to_owned());
    }
    let own = server
        .function::<Value>("agent.secret_scope:get_secret", (KEY, ""))
        .await;
    let own = quiet(own)?.map_or_default(|key| strip(&or_nothing(&key)).to_owned());
    if !own.is_empty() {
        return Ok(own);
    }
    let own: Option<String> = variable(server, KEY).await?;
    Ok(own.map_or_default(|key| strip(&key).to_owned()))
}

/// What the profile allows its bot to do. The look needs the keys of exactly this profile.
async fn policy<'a>(server: &Live<'a>, profile: &str) -> Done<Option<Live<'a>>> {
    let find = server.other("gateway.hosted_room_execution_policy:execution_policy_mapping");
    let find = find.make_named("", (), json!({"target_profile": profile}));
    if !is_bound(server).await? {
        return find.await;
    }
    let own: [String; 2] = [
        server.function(here!("_current_profile"), ()).await?,
        server.function(here!("_profile_name"), ()).await?,
    ];
    let mut home = Value::Null;
    if !own.iter().any(|own| own == profile) {
        let other = server.other(here!("_foreign_profile_home"));
        home = made("builtins:str", &[other.part_of("", [profile]).await?]);
    }
    let scope = [json!({"profile_home": home})];
    server
        .within("_session_profile_runtime_scope", scope, find)
        .await
}

/// Whether the results of runs for other gateways are still there after a restart.
async fn keeps_runs(server: &Live<'_>) -> Done<bool> {
    if !is_bound(server).await? {
        return Ok(true);
    }
    let runs = if let Some(runs) = server.child(RUNS).await? {
        runs
    } else {
        // The older server has no HTTP interface, so it opens the same file itself.
        let lock = server.other(here!("_run_store_lock"));
        let open = async {
            if let Some(runs) = server.child(RUNS).await? {
                return Ok(runs);
            }
            let new = "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore";
            let new = must(server.made_by(new, ()).await?)?;
            server.set(RUNS, &new).await?;
            Ok(new)
        };
        lock.hold("", open).await?
    };
    let keeps: Option<Value> = runs.known_field("durable").await?;
    Ok(keeps.as_ref().is_some_and(is_true))
}
