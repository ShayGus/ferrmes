//! How a gateway that runs begins to serve a profile, also when it started with only one.

use serde_json::{Value, json};

use super::{
    Homes, SIGNATURE, SIGNATURES, TO_THREAD, dict_or_new, is_set, may_pass, own, path, quiet, says,
};
use crate::gateway::{
    profiles::http::{ask, is_a, later, made, part_of, text_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

macro_rules! gateway {
    ($name:literal) => {
        concat!(
            "gateway.run_profile_reconcile:GatewayProfileReconcileMixin.",
            $name
        )
    };
}
/// Why a gateway serves only one profile.
const ONLY_ONE: &str = "hermes_cli.gateway_multiplex_mode:SINGLE_PROFILE_REASON";
const NOT_WANTED: &str = "hermes_cli.gateway_multiplex_mode:AUTO_MIGRATION_OPTED_OUT_REASON";
const DECISION: &str = "hermes_cli.gateway_multiplex_mode:MultiplexDecision";
const BLOCKER: &str = "_single_profile_blocker_logged";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.run_profile_reconcile:_added_profile_candidate",
        &[],
        |call| Box::pin(async move { Some(Answer::result(candidate(&call).await)) }),
    ),
    Rule::flow(
        "gateway.run_profile_reconcile:_added_profile_blocker",
        &[],
        |call| Box::pin(async move { Some(Answer::result(blocker(&call).await)) }),
    ),
    Rule::flow(gateway!("_multiplex_for_added_profile"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let begin = own.within("_reconcile_lock", (), begin(&call, &own));
            Some(Answer::result(begin.await))
        })
    })
    .in_step(),
    Rule::flow(gateway!("_serve_profile_runtime"), &[], |call| {
        Box::pin(async move { Some(Answer::result(serve(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_live_resource_claims"), &[], |call| {
        Box::pin(async move { Some(Answer::result(claims(&call).await)) })
    }),
    Rule::flow(gateway!("_after_profiles_added"), &[], |call| {
        Box::pin(async move { Some(Answer::result(after(&call).await)) })
    })
    .in_step(),
];

/// The home of a gateway that serves one profile only because there was no other one, if there is another one now.
async fn candidate(call: &Call) -> Result<Value, HermesError> {
    let reason = "hermes_cli.gateway_multiplex_mode:recorded_standalone_reason";
    let reason = made(reason, json!([]));
    let may_change = json!([[Object::name(ONLY_ONE), Object::name(NOT_WANTED)], reason]);
    if !ask(call, "operator:contains", may_change).await? {
        return Ok(Value::Null);
    }
    let real = async |home: &'static str| {
        let home = json!([made(home, json!([]))]);
        ask::<Value>(call, "pathlib:Path.resolve", home).await
    };
    let first = real("hermes_constants:get_process_hermes_home").await?;
    // Only the usual home can serve more than one profile.
    if first != real("hermes_constants:get_default_hermes_root").await? {
        return Ok(Value::Null);
    }
    let all = Live::name(call, "hermes_cli.profiles:profiles_to_serve");
    let named = json!({"multiplex": true, "include_parked": true, "include_run_elsewhere": true});
    let all: Vec<Value> = all.call_named("", (), named).await?;
    Ok(if all.len() < 2 { Value::Null } else { first })
}

async fn blocker(call: &Call) -> Result<Value, HermesError> {
    let is_off = "hermes_cli.gateway_migrate_guards:auto_migration_opted_out";
    let Truth(is_off) = ask(call, is_off, json!([Object::argument("launch")])).await?;
    if is_off {
        return Ok(json!(Object::name(NOT_WANTED)));
    }
    let blocker = "hermes_cli.gateway_multiplex_mode:implicit_multiplex_blocker";
    ask(call, blocker, json!([])).await
}

/// Begins to serve more than one profile without a new start. Work that runs keeps its profile. The lock lets only one
/// check do this, and a check that comes later finds it done.
async fn begin(call: &Call, own: &Live<'_>) -> Result<bool, HermesError> {
    if says(own, "_multiplex_on").await? {
        return Ok(true);
    }
    let is_open = async || {
        Ok::<_, HermesError>(is_set(own, "_running").await? && !is_set(own, "_draining").await?)
    };
    if !is_open().await? {
        return Ok(false);
    }
    let find = Object::name("gateway.run_profile_reconcile:_added_profile_candidate");
    let home: Value = ask(call, TO_THREAD, json!([find])).await?;
    if home.is_null() {
        return Ok(false);
    }
    let check = Object::name("gateway.run_profile_reconcile:_added_profile_blocker");
    let check = own.call::<Option<String>>("_run_housekeeping_in_executor", json!([check, home]));
    if let Some(blocker) = check.await? {
        blocked(call, own, &blocker).await?;
        return Ok(false);
    }
    // Before the change, because another check could run while this one waits, and find no served profile.
    let state = json!([Object::name(SIGNATURE), home]);
    let state: Value = ask(call, TO_THREAD, state).await?;
    if !is_open().await? {
        return Ok(false);
    }
    // From here on, a secret without a profile is an error. So no profile gets the secrets of the first one.
    let guard = "tui_gateway.launch_profile_policy:activate_multi_profile_hosting";
    ask::<Value>(call, guard, json!([])).await?;
    let key = made("hermes_constants:hermes_home_key", json!([home]));
    let rekey = "tools.mcp.models:rekey_unscoped_connections";
    ask::<Value>(call, rekey, json!([key])).await?;
    let settings = own.part("config").await?;
    settings.set("multiplex_profiles", true).await?;
    let first = Tuple {
        items: ("default", &home),
    };
    let homes = Tuple { items: [&first] };
    settings.set("_runtime_profile_homes", homes).await?;
    if let Some(registry) = own.child("session_authorities").await? {
        registry.set("multiplexed", true).await?;
    }
    rewire(own).await?;
    let states = json!([own
        .child(SIGNATURES)
        .await?
        .map_or(json!({}), |states| json!(states))]);
    let states = own.other("builtins:dict").part_of("", states).await?;
    states
        .call::<Value>("__setitem__", json!(["default", state]))
        .await?;
    own.set(SIGNATURES, states).await?;
    own.call::<Value>("_record_served_profiles", json!(["default", [first]]))
        .await?;
    let decision = json!([true, "default", "a second profile was created"]);
    let write = "hermes_cli.gateway_multiplex_mode:log_multiplex_decision";
    ask::<Value>(call, write, json!([made(DECISION, decision)])).await?;
    tracing::info!(
        "[MULTIPLEX] A second profile exists; serving every profile from this process (no restart)"
    );
    Ok(true)
}

async fn blocked(call: &Call, own: &Live<'_>, blocker: &str) -> Result<(), HermesError> {
    if own.field::<Option<String>>(BLOCKER).await?.as_deref() != Some(blocker) {
        tracing::warn!(
            "[MULTIPLEX] A new profile exists but this gateway stays standalone: {blocker}"
        );
        own.set(BLOCKER, blocker).await?;
    }
    if ask(
        call,
        "operator:eq",
        json!([blocker, Object::name(NOT_WANTED)]),
    )
    .await?
    {
        // Other programs show this reason to the person.
        let decision = made(DECISION, json!([false, "guard", blocker]));
        let save = "hermes_cli.gateway_multiplex_mode:record_multiplex_decision";
        ask::<Value>(call, save, json!([decision])).await?;
    }
    Ok(())
}

/// The bots of the first profile now also find the profile of each message.
async fn rewire(own: &Live<'_>) -> Result<(), HermesError> {
    let bots = own.other("builtins:list");
    let bots = bots
        .part_of("", [later(own, "adapters.values", json!([]), json!({}))])
        .await?;
    for place in 0..bots.length().await? {
        let Some(bot) = bots.item(place).await? else {
            continue;
        };
        for (set, handler) in [
            ("set_message_handler", "_primary_message_handler"),
            ("set_busy_session_handler", "_primary_busy_session_handler"),
            (
                "set_platform_event_handler",
                "_primary_platform_event_handler",
            ),
        ] {
            let handler = own.make(handler, ()).await?;
            bot.call::<Value>(set, [handler]).await?;
        }
    }
    Ok(())
}

/// Takes the home for this gateway and opens its storage. The result is the reason if it cannot.
async fn serve(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let name: String = call.get("name").unwrap_or_default();
    let (profile, home) = (Object::argument("name"), Object::argument("home"));
    let args = json!([own, profile, home]);
    let take = "gateway.run_runtime:reserve_profile_home_in_worker";
    if let Err(error) = ask::<Value>(call, take, args.clone()).await {
        let owned = Object::name("gateway.runtime_ownership:OwnershipConflict");
        let classes = Tuple {
            items: [owned, Object::name("builtins:OSError")],
        };
        if !is_a(call, &error, classes).await {
            return Err(error);
        }
        let problem = text_of(call, &error).await;
        tracing::error!("[MULTIPLEX] Profile '{name}' not served: {problem}");
        return Ok(json!(format!("home owned by another gateway: {problem}")));
    }
    let Some(registry) = own.child("session_authorities").await? else {
        return Ok(Value::Null);
    };
    let serve = "gateway.run_runtime:serve_profile_runtime";
    let error = match ask::<Value>(call, serve, args).await {
        Err(error) if may_pass(&error) => error,
        done => return done.map(|_| Value::Null),
    };
    let problem = text_of(call, &error).await;
    if registry.make("for_home", [&home]).await?.is_some() {
        // Some work of the failed try can still write to this home. So the home stays taken, and only this profile
        // waits.
        tracing::error!(
            "[MULTIPLEX] Profile '{name}' not served ({problem}); a turn outlived its Stop, ownership retained"
        );
        let reason = format!("stopping after a failed serve; ownership retained: {problem}");
        return Ok(json!(reason));
    }
    tracing::error!(
        "[MULTIPLEX] Profile '{name}' not served: its session store is unusable: {problem}"
    );
    let free = "gateway.run_runtime:release_profile_home";
    ask::<Value>(call, free, json!([own, home])).await?;
    Ok(json!(format!("session store unusable: {problem}")))
}

/// Which profile has which bot now. So a new profile with the token of a bot that runs does not start a second one.
async fn claims(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let claimed = own
        .part_of("_primary_resource_claims", [Object::argument("active")])
        .await?;
    let profiles = dict_or_new(&own, "_profile_adapters").await?;
    let names: Vec<String> = ask(call, "builtins:list", json!([profiles])).await?;
    for name in names {
        let bots = later(&profiles, "get", json!([name]), json!({}));
        let bots = later(bots, "items", json!([]), json!({}));
        let bots = own.other("builtins:list").part_of("", [bots]).await?;
        for place in 0..bots.length().await? {
            let Some(bot) = bots.item(place).await? else {
                continue;
            };
            let (app, adapter) = (bot.item(0).await?, bot.item(1).await?);
            let Some(all) = own.make("_adapter_claims", json!([app, adapter])).await? else {
                continue;
            };
            for place in 0..all.length().await? {
                if let Some(claim) = all.item(place).await? {
                    claimed
                        .call::<Value>("__setitem__", json!([claim, name]))
                        .await?;
                }
            }
        }
    }
    Ok(json!(claimed))
}

/// The other things that a start does for each profile: its log, and the tools of its servers.
async fn after(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let log = "gateway.run:_enable_multiplex_log_routing";
    let log = async {
        let config = own.part("config").await?;
        ask::<Value>(call, log, json!([config])).await
    };
    quiet(log, |error| {
        let kind = error.class_name();
        tracing::debug!("log routing refresh failed: {kind}");
    })
    .await?;
    let profiles: Vec<Tuple<(String, Value)>> = ask(
        call,
        "builtins:list",
        json!([Object::argument("profile_homes")]),
    )
    .await?;
    let homes: Homes = profiles.into_iter().map(|profile| profile.items).collect();
    let event_loop = Live::name(call, "asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    for (name, home) in &homes {
        let find = async {
            // A thread does the search with the profile of this scope. Nobody is there who could log in.
            let context = Live::name(call, "contextvars:copy_context")
                .part_of("", ())
                .await?;
            let run = part_of(context, "run");
            let find = Object::name("tools.mcp.manager:discover_mcp_tools");
            event_loop
                .call::<Value>("run_in_executor", json!([null, run, find]))
                .await
        };
        let quiet_login = Live::name(call, "tools.mcp.auth:suppress_interactive_oauth");
        let scope = Live::name(call, "gateway.run:_async_profile_runtime_scope");
        let find = scope.within("", [path(home)], quiet_login.within("", (), find));
        quiet(find, |error| {
            let kind = error.class_name();
            tracing::warn!("MCP tool discovery failed for profile '{name}': {kind}");
        })
        .await?;
    }
    Ok(Value::Null)
}
