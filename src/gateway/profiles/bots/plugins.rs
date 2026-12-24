//! What the running bots do when a plugin comes or changes: they take the new handlers of the plugin.
//!
//! The handlers themselves are objects of the Python library of each app, so the functions that put them in and take
//! them out stay in Python as long as the app does.

use serde_json::{Value, json};

use super::{HOME_SCOPE, get, keys, name_of, of_profile};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::{SERVED, dict_in, dict_or_new, first_profile, own, path, says},
    },
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

macro_rules! rewire {
    ($name:literal) => {
        concat!("gateway.run_plugin_rewire:", $name)
    };
}
macro_rules! gateway {
    ($name:literal) => {
        concat!("gateway.run_plugin_rewire:GatewayPluginRewireMixin.", $name)
    };
}

const LOADED: &str = gateway!("_subscribe_plugin_rewire.<locals>._on_loaded");
const RELOADED: &str = gateway!("_subscribe_plugin_rewire.<locals>._on_reloaded");
const LEAVE: &str = gateway!("_subscribe_plugin_rewire.<locals>._unsubscribe");
const HANDLER: &str = rewire!("reload_plugins_verb.<locals>._handler");
const SERVERS: &str = rewire!("_reconcile_plugin_mcp_servers.<locals>._reconcile");
const ON_LOOP: &str = rewire!("_on_loop");
const BOTS_NOW: &str = rewire!("_live_adapters");
const WAIT: &str = rewire!("_PLATFORM_SETTLE_WAIT_S");
const MCP_WAIT: &str = rewire!("_MCP_CONNECT_WAIT_S");
const FIRST_SCOPE: &str = "gateway.run_turn:GatewayTurnMixin._standalone_launch_scope";
const RECONCILE: &str = "_schedule_platform_reconcile";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_subscribe_plugin_rewire"), &[], |call| {
        Box::pin(async move { Some(Answer::result(subscribe(&call).await)) })
    }),
    Rule::flow(LOADED, &[], |call| {
        Box::pin(async move { Some(Answer::result(came(&call, "plugin-loaded").await)) })
    }),
    Rule::flow(RELOADED, &[], |call| {
        Box::pin(async move { Some(Answer::result(came(&call, "plugin-reloaded").await)) })
    }),
    Rule::flow(LEAVE, &[], |call| {
        Box::pin(async move { Some(Answer::result(leave(&call).await)) })
    }),
    Rule::flow(gateway!("_rewire_plugin_handlers"), &[], |call| {
        Box::pin(async move { Some(Answer::result(rewire(&call).await)) })
    }),
    Rule::flow(rewire!("reload_plugins_verb"), &[], |call| {
        Box::pin(async move {
            let runner = Live::argument(&call, "runner");
            // The other program can leave `params` out.
            let known = json!({"runner": runner, "loop": Object::argument("loop"), "params": null});
            let handler = runner.callback(HANDLER, known, &["params"]).await;
            Some(Answer::result(handler.map(|handler| json!(handler))))
        })
    }),
    Rule::flow(HANDLER, &[], |call| {
        Box::pin(async move { Some(Answer::result(answer(&call).await)) })
    }),
    Rule::flow(rewire!("_reconcile_plugin_mcp_servers"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect_servers(&call).await)) })
    }),
    Rule::flow(SERVERS, &[], |call| {
        Box::pin(async move { Some(Answer::result(reconcile_servers(&call).await)) })
    }),
    Rule::flow(ON_LOOP, &[], |call| {
        Box::pin(async move { Some(Answer::result(on_loop(&call).await)) })
    }),
    Rule::flow(rewire!("_settle_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(settle(&call).await)) })
    }),
    Rule::flow(BOTS_NOW, &[], |call| {
        Box::pin(async move { Some(Answer::result(bots_now(&call).await)) })
    })
    .in_step(),
];

/// Listens to the plugins of a profile, once for each of their managers.
async fn subscribe(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let manager = Live::argument(call, "manager");
    let known = dict_in(&own, "_plugin_rewire_unsubscribe").await?;
    let key: Option<Value> = manager.known_field("scope_key").await?;
    let key = key
        .filter(is_true)
        .unwrap_or_else(|| made("builtins:id", json!([manager])));
    let key: String = ask(call, "builtins:str", json!([key])).await?;
    let Truth(is_known) = known.call("__contains__", [&key]).await?;
    if is_known {
        return Ok(Value::Null);
    }
    let event_loop = Live::name(call, "asyncio:get_running_loop");
    let event_loop = match event_loop.make("", ()).await {
        Err(error) if error.is("builtins:RuntimeError") => None,
        event_loop => event_loop?,
    };
    let given = json!({
        "self": own,
        "profile_name": Object::argument("profile_name"),
        "profile_home": Object::argument("profile_home"),
        "loop": event_loop,
    });
    let came = own.callback(LOADED, given.clone(), &["_names"]).await?;
    let leave_loaded = manager.make("on_plugin_loaded", [came]).await?;
    let leave_reloaded = match manager.child("on_plugins_reloaded").await? {
        Some(listen) if is_callable(&listen).await? => {
            let came = own.callback(RELOADED, given, &["_keys"]).await?;
            listen.make("", [came]).await?
        }
        _ => None,
    };
    let given = json!({"unsub_loaded": leave_loaded, "unsub_reloaded": leave_reloaded});
    let leave = own.callback(LEAVE, given, &[]).await?;
    known
        .call::<Value>("__setitem__", json!([key, leave]))
        .await?;
    Ok(Value::Null)
}

async fn is_callable(object: &Live<'_>) -> Result<bool, HermesError> {
    let Truth(is_callable) = object.function("builtins:callable", [object]).await?;
    Ok(is_callable)
}

/// A plugin came or changed. The thread that found it can be any one, and the bots belong to the event loop, so both
/// steps go there. They get an empty context: the settings of this thread can be those of another profile.
async fn came(call: &Call, reason: &str) -> Result<Value, HermesError> {
    let own = own(call);
    let Some(event_loop) = Live::optional(call, "loop") else {
        return Ok(Value::Null);
    };
    if says(&event_loop, "is_closed").await? {
        return Ok(Value::Null);
    }
    let start = async |step: Value, args: [Value; 2]| {
        let [first, second] = args;
        let named = json!({"context": made("contextvars:Context", json!([]))});
        event_loop
            .call_named::<Value>("call_soon_threadsafe", json!([step, first, second]), named)
            .await
    };
    let given = |name| json!(Object::argument(name));
    let args = [given("profile_name"), given("profile_home")];
    start(part_of(&own, "_rewire_plugin_handlers"), args).await?;
    // The plugin can be an app that the profile wants, or the new code of one.
    if reason == "plugin-loaded" || is_method(&own, RECONCILE).await? {
        let args = [given("profile_name"), json!(reason)];
        start(part_of(&own, RECONCILE), args).await?;
    }
    Ok(Value::Null)
}

async fn is_method(object: &Live<'_>, name: &str) -> Result<bool, HermesError> {
    match object.child(name).await? {
        Some(method) => is_callable(&method).await,
        None => Ok(false),
    }
}

async fn leave(call: &Call) -> Result<Value, HermesError> {
    let leave_loaded = Live::argument(call, "unsub_loaded");
    leave_loaded.call::<Value>("", ()).await?;
    if let Some(leave_reloaded) = Live::optional(call, "unsub_reloaded")
        && is_callable(&leave_reloaded).await?
    {
        leave_reloaded.call::<Value>("", ()).await?;
    }
    Ok(Value::Null)
}

/// The bots of a profile that have a connection, as a new dictionary. No name is the first profile.
async fn bots_of<'a>(runner: &Live<'a>, profile: Option<&str>) -> Result<Live<'a>, HermesError> {
    let bots = match profile {
        None => runner.child("adapters").await?,
        Some(profile) => of_profile(runner, "_profile_adapters", profile).await?,
    };
    let copy = runner.other("builtins:dict");
    match bots {
        Some(bots) if bots.is_true().await? => copy.part_of("", [bots]).await,
        _ => copy.part_of("", ()).await,
    }
}

async fn bots_now(call: &Call) -> Result<Value, HermesError> {
    let profile: Option<String> = call.get("profile_name").flatten();
    let bots = bots_of(&Live::argument(call, "runner"), profile.as_deref()).await?;
    Ok(json!(bots))
}

/// Gives the handlers of the plugins to each bot of one profile. Returns the number of the bots.
async fn rewire(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: Option<String> = call.get("profile_name").flatten();
    let bots = bots_of(&own, profile.as_deref()).await?;
    let apps = keys(&bots).await?;
    if apps.is_empty() {
        return Ok(json!(0));
    }
    let work = async {
        let mut count = 0;
        for app in &apps {
            let Some(bot) = get(&bots, app).await? else {
                continue;
            };
            match bot.call::<Value>("rewire_plugin_handlers", ()).await {
                Err(error) if error.is_cancel() => return Err(error),
                Err(error) => {
                    let (name, kind) = (name_of(app), error.class_name());
                    tracing::warn!("[{name}] plugin handler re-wire failed: {kind}");
                }
                Ok(_) => count += 1,
            }
        }
        Ok(count)
    };
    let count: usize = match Live::optional(call, "profile_home") {
        Some(home) => {
            let scope = Live::name(call, HOME_SCOPE);
            let named = json!({"hydrate_secrets": false});
            scope.within_named("", [home], named, work).await?
        }
        None => work.await?,
    };
    let whose = profile.filter(|profile| !profile.is_empty());
    let whose = whose.map_or_else(String::new, |profile| format!(" for profile '{profile}'"));
    tracing::info!("Re-wired plugin handlers on {count} adapter(s){whose}");
    Ok(json!(count))
}

/// Loads the plugins again for `hermes plugins install` and for the desktop app. Only the home of the gateway and the
/// homes of the served profiles are allowed.
async fn answer(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let key = async |home: &Value| {
        ask::<Value>(call, "hermes_constants:hermes_home_key", json!([home])).await
    };
    let own_home = path(made("hermes_constants:get_hermes_home", json!([])));
    let home = match Live::optional(call, "params") {
        Some(params) => params.call("get", ["home"]).await?,
        None => Value::Null,
    };
    let Truth(is_given) = ask(call, "builtins:bool", json!([home])).await?;
    let home = if is_given { &home } else { &own_home };
    let home = path(made("builtins:str", json!([home])));
    let home: Value = ask(call, "pathlib:Path.expanduser", json!([home])).await?;
    let text: String = ask(call, "builtins:str", json!([home])).await?;
    let wanted = key(&home).await?;
    let mut profile = None;
    if wanted != key(&own_home).await? {
        let served = dict_or_new(&runner, SERVED).await?;
        for name in keys(&served).await? {
            let home: Value = served.call("__getitem__", [&name]).await?;
            if key(&home).await? == wanted {
                profile = Some(ask::<String>(call, "builtins:str", json!([name])).await?);
                break;
            }
        }
        if profile.is_none() {
            let error = "home is not served by this gateway";
            return Ok(json!({"reloaded": false, "error": error, "home": text}));
        }
        let first = first_profile(&runner).await?;
        profile = profile.filter(|profile| *profile != first);
    }
    let event_loop = Object::argument("loop");
    let bots = made(BOTS_NOW, json!([runner, profile]));
    let before = Live::name(call, ON_LOOP);
    let before = before.make("", json!([event_loop, bots, 5.0])).await?;
    let load = load(call);
    let (names, active) = if profile.as_ref().is_some_and(|profile| !profile.is_empty()) {
        let scope = Live::name(call, HOME_SCOPE);
        let named = json!({"hydrate_secrets": false});
        scope.within_named("", [&home], named, load).await?
    } else {
        load.await?
    };
    let servers = rewire!("_reconcile_plugin_mcp_servers");
    ask::<Value>(call, servers, json!([runner, home])).await?;
    let before = match before {
        Some(before) if before.is_true().await? => json!(before),
        _ => json!({}),
    };
    let args = json!([runner, event_loop, profile, before]);
    let state: serde_json::Map<String, Value> =
        ask(call, rewire!("_settle_platforms"), args).await?;
    let mut answer = json!({
        "reloaded": true, "home": text, "plugins": names, "activations": active,
    });
    for (name, value) in state {
        answer[name] = value;
    }
    Ok(answer)
}

/// Looks for the plugins again. Returns their names and what each one needs before it works.
async fn load(call: &Call) -> Result<(Value, Vec<Value>), HermesError> {
    let find = Live::name(call, "hermes_cli.plugins:discover_plugins");
    find.call_named::<Value>("", (), json!({"force": true}))
        .await?;
    let manager = Live::name(call, "hermes_cli.plugins:get_plugin_manager");
    let manager = manager.part_of("", ()).await?;
    let names = manager.part("_plugins").await?;
    let names = ask(call, "builtins:sorted", json!([names])).await?;
    let mut active: Vec<Value> = Vec::new();
    for summary in [
        "hermes_cli.plugins_activation:activation_summaries",
        // A plugin that misses a package needs a new start of the gateway.
        "hermes_cli.plugins_activation:dependency_blocked_summaries",
    ] {
        active.extend(ask::<Vec<Value>>(call, summary, json!([manager])).await?);
    }
    Ok((names, active))
}

/// Connects the tool servers of a new plugin now, so that the next chat has its tools. A slow one goes on in its
/// thread.
async fn connect_servers(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let is_multiplex = match runner.child("config").await? {
        Some(config) => config.known_field::<Truth>("multiplex_profiles").await?,
        None => None,
    };
    let is_multiplex = is_multiplex.is_some_and(|Truth(is_multiplex)| is_multiplex);
    let known = json!({"home": Object::argument("home"), "multiplex": is_multiplex});
    let work = runner.callback(SERVERS, known, &[]).await?;
    let thread = Live::name(call, rewire!("threading.Thread"));
    let named = json!({"target": work, "name": "reload-plugins-mcp", "daemon": true});
    let thread = thread.part_of_named("", (), named).await?;
    thread.call::<Value>("start", ()).await?;
    let limit = json!({"timeout": Object::name(MCP_WAIT)});
    thread.call_named::<Value>("join", (), limit).await?;
    Ok(Value::Null)
}

async fn reconcile_servers(call: &Call) -> Result<Value, HermesError> {
    let home = Object::argument("home");
    let (scope, args) = if call.get("multiplex").unwrap_or_default() {
        (HOME_SCOPE, json!([home]))
    } else {
        (FIRST_SCOPE, json!([]))
    };
    let work = async {
        let quiet = Live::name(call, "tools.mcp.auth:suppress_interactive_oauth");
        let update = "tools.mcp.manager:reconcile_mcp_servers_with_config";
        let update = quiet.within("", (), async {
            ask::<Value>(call, update, json!([])).await
        });
        Live::name(call, scope).within("", args, update).await
    };
    let home: String = ask(call, "builtins:str", json!([home])).await?;
    match work.await {
        Err(error) if error.is_cancel() => return Err(error),
        Err(error) => {
            let kind = error.class_name();
            tracing::warn!("MCP reconcile after reload-plugins failed for {home}: {kind}");
        }
        Ok(result) if is_true(&result["removed"]) || is_true(&result["added"]) => {
            let list = |name: &str| str_of(&result[name]);
            tracing::info!(
                "MCP servers reconciled after reload-plugins ({home}): removed={} added={}",
                list("removed"),
                list("added")
            );
        }
        Ok(_) => {}
    }
    Ok(Value::Null)
}

/// The result of some work in the event loop, for another thread. Without an answer in this time the work goes on.
async fn on_loop(call: &Call) -> Result<Value, HermesError> {
    let given = Object::argument;
    let start = Live::name(call, "asyncio:run_coroutine_threadsafe");
    let work = async {
        let work = start.part_of("", [given("coro"), given("loop")]).await?;
        work.make_named("result", (), json!({"timeout": given("timeout")}))
            .await
    };
    match work.await {
        Err(error) if !error.is_cancel() => {
            let (time, kind): (f64, _) =
                (call.get("timeout").unwrap_or_default(), error.class_name());
            tracing::debug!(
                "reload-plugins: the gateway loop did not answer within {time:.0}s: {kind}"
            );
            Ok(Value::Null)
        }
        result => Ok(json!(result?)),
    }
}

/// Brings the apps of the profile in line with the new code of the plugins, and says which ones started again.
async fn settle(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let (event_loop, profile) = (Object::argument("loop"), Object::argument("profile_name"));
    let on_loop = Live::name(call, ON_LOOP);
    let mut is_pending = false;
    if is_method(&runner, "reconcile_profile_platforms").await? {
        let reason = json!({"reason": "reload-plugins"});
        let work = later(
            &runner,
            "reconcile_profile_platforms",
            json!([profile]),
            reason,
        );
        let args = json!([event_loop, work, Object::name(WAIT)]);
        is_pending = match on_loop.make("", args).await? {
            Some(receipt) => receipt.call::<Truth>("get", ["pending"]).await?.0,
            None => true,
        };
    }
    let bots = made(BOTS_NOW, json!([runner, profile]));
    let after = on_loop.make("", json!([event_loop, bots, 5.0])).await?;
    let Some(after) = after else {
        return Ok(json!({
            "adapters_rewired": null, "platforms_restarted": [], "platforms_pending": is_pending,
        }));
    };
    let before = Live::argument(call, "before");
    let apps = keys(&after).await?;
    let mut restarted = Vec::new();
    for app in &apps {
        let (Some(old), Some(new)) = (get(&before, app).await?, get(&after, app).await?) else {
            continue;
        };
        if !old.same(&new).await? {
            restarted.push(name_of(app));
        }
    }
    restarted.sort_unstable();
    Ok(json!({
        "adapters_rewired": apps.len(),
        "platforms_restarted": restarted,
        "platforms_pending": is_pending,
    }))
}
