//! What the older terminal server does for all its open chats: their tools after a change of the plugins or of the MCP
//! servers, and the places that they hold in the list of chats of this computer. In a gateway it has no open chat.

use serde_json::{Map, Value, json};

use super::{list_of, server, sessions_of_program};
use crate::gateway::{
    commands::{
        loose::to_text,
        step::{Step, each, except},
    },
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.session_lifecycle:_own_live_lease_ids",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_sessions");
            held(&any, Live::optional(&call, "exclude"))
                .await
                .map(|items| {
                    json!(Set {
                        items,
                        is_frozen: false
                    })
                })
        }
    ),
    function!(
        "tui_gateway.session_lifecycle:_reap_stale_deferred_leases",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_deferred_active_session_leases");
            free_old(&any, call.get("now")?).await
        }
    ),
    function!(
        "tui_gateway.session_lifecycle:_session_not_owned_err",
        |call| {
            let error = Live::argument(&call, "exc");
            let (id, why): (Value, HermesError) = (call.get("rid")?, call.get("exc")?);
            error.field::<Value>("reason").await.map(|reason| {
                let error =
                    json!({"code": 4090, "message": why.text(), "data": {"reason": reason}});
                json!({"jsonrpc": "2.0", "id": id, "error": error})
            })
        }
    ),
    function!("tui_gateway.methods_tools:_busy_error", |call| {
        let session = Live::argument(&call, "session");
        let (id, command) = (call.get("rid")?, call.get("cmd")?);
        busy(&session, id, command).await
    }),
    function!("tui_gateway.methods_tools:_session_toolsets", |call| {
        let any = Live::name(&call, "tui_gateway.server:_load_enabled_toolsets");
        sets(&any, Live::optional(&call, "session")).await
    }),
    function!("tui_gateway.methods_tools:_toolset_rows", |call| {
        let any = Live::name(&call, "tui_gateway.server:_sessions");
        let Plain(Value::Object(params)) = call.get("params")? else {
            return None;
        };
        rows(&any, &params, call.get("with_tools")?).await
    }),
    function!("tui_gateway.methods_tools:_refresh_live_sessions", |call| {
        let any = Live::name(&call, "tui_gateway.server:_sessions");
        let note = Live::optional(&call, "plugin_note");
        let is_same_start: bool = call.get("preserve_prefix")?;
        give_tools(&any, call.get("home")?, is_same_start, note)
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "tui_gateway.methods_tools:refresh_plugin_sessions",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_refresh_live_sessions");
            let (home, key, text): (Value, Value, Value) = (
                call.get("home")?,
                call.get("plugin_key")?,
                call.get("note")?,
            );
            let note = is_true(&text).then(|| Tuple { items: (key, text) });
            let named = json!({"preserve_prefix": true, "plugin_note": note});
            any.call_named::<Value>("", [home], named).await
        }
    ),
    function!(
        "tui_gateway.methods_tools:_ensure_plugin_activation_listener",
        |call| {
            listen(&Live::name(
                &call,
                "tui_gateway.server:_plugin_activation_subscribed",
            ))
            .await
        }
    ),
    function!(ON_LOADED, |call| {
        let plugins = Live::argument(&call, "summaries");
        remember(&plugins).await
    }),
];

const ON_LOADED: &str =
    "tui_gateway.methods_tools:_ensure_plugin_activation_listener.<locals>._on_loaded";

/// The places of the open chats, and those that a closed chat still needs.
async fn held(any: &Live<'_>, other: Option<Live<'_>>) -> Step<Vec<String>> {
    let sessions = server(any, "_sessions");
    let work = async {
        let mut ids = Vec::new();
        let all = list_of(any, sessions.part_of("values", ()).await?).await?;
        for index in 0..all.length().await? {
            let Some(session) = all.item(index).await? else {
                continue;
            };
            let Some(place) = session.make("get", ["active_session_lease"]).await? else {
                continue;
            };
            let is_other = match &other {
                Some(other) => place.same(other).await?,
                None => false,
            };
            if !is_other {
                ids.push(to_text(&place.field("lease_id").await?));
            }
        }
        let late = server(any, "_deferred_active_session_leases");
        let late: Vec<String> = list_of(any, late).await?.field("").await?;
        ids.extend(late);
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    };
    server(any, "_sessions_lock").hold("", work).await
}

/// Frees the places of closed chats whose helper program never answered.
async fn free_old(any: &Live<'_>, now: Option<f64>) -> Step<Value> {
    let now = match now {
        Some(now) => now,
        None => server(any, "time.time").call("", ()).await?,
    };
    let ages = server(any, "_deferred_active_session_lease_ages");
    let longest: f64 = server(any, "_DEFERRED_ACTIVE_SESSION_LEASE_TTL_SECONDS")
        .field("")
        .await?;
    let known: Vec<Tuple<(String, f64)>> = list_of(any, ages.part_of("items", ()).await?)
        .await?
        .field("")
        .await?;
    let old = known
        .into_iter()
        .filter(|place| now - place.items.1 > longest);
    let mut count = 0;
    for Tuple { items: (id, _) } in old {
        ages.call::<Value>("pop", (&id, Value::Null)).await?;
        let places = server(any, "_deferred_active_session_leases");
        let Some(place) = places.make("pop", (&id, Value::Null)).await? else {
            continue;
        };
        let release = place.part("release").await?;
        let retry = server(any, "_lease_retry");
        if let Some(error) = retry.make("", (3, release)).await? {
            let why: String = any.function("builtins:str", [error]).await?;
            tracing::warn!(
                "Failed to force-release stale deferred active session lease {id}: {why}"
            );
            continue;
        }
        tracing::warn!(
            "Force-released deferred active session lease {id} held past {longest:.0}s without a compute-host \
             settlement (zombie concurrency slot, #62823)"
        );
        count += 1;
    }
    Ok(count.into())
}

/// The error for a command that cannot run while the chat works, or nothing.
async fn busy(session: &Live<'_>, id: Value, command: String) -> Step<Value> {
    let is_set = async |name: &str| Step::Ok(is_true(&session.call("get", [name]).await?));
    if !is_set("running").await? {
        return Ok(Value::Null);
    }
    let is_short = is_set("_manual_compress_active").await?;
    let text: Value = server(session, "busy_message")
        .call("", (command, is_short))
        .await?;
    Ok(json!({"jsonrpc": "2.0", "id": id, "error": {"code": 4009, "message": text}}))
}

/// The tools that a chat has, and those that it must not use. `None` is all.
async fn sets(any: &Live<'_>, session: Option<Live<'_>>) -> Step<Value> {
    if let Some(session) = &session
        && session.is_true().await?
        && let Some(agent) = session.make("get", ["agent"]).await?
    {
        let on: Option<Value> = agent.known_field("enabled_toolsets").await?;
        let off: Option<Value> = agent.known_field("disabled_toolsets").await?;
        return Ok(json!(Tuple { items: (on, off) }));
    }
    let scope = server(any, "_session_profile_runtime_scope");
    let profile = match &session {
        Some(session) if session.is_true().await? => json!(session),
        _ => json!({}),
    };
    let work = async {
        let app: Value = server(any, "_session_source").call("", [&session]).await?;
        let app: Value = server(any, "_resolve_agent_platform")
            .call("", [app])
            .await?;
        let on: Value = server(any, "_load_enabled_toolsets")
            .call("", [app])
            .await?;
        let off: Value = server(any, "_load_disabled_toolsets").call("", ()).await?;
        Ok(json!(Tuple { items: (on, off) }))
    };
    scope.within("", [profile], work).await
}

/// All groups of tools, and which are on in this chat.
async fn rows(any: &Live<'_>, params: &Map<String, Value>, has_tools: bool) -> Step<Value> {
    let id = params.get("session_id").cloned().unwrap_or("".into());
    let session = server(any, "_sessions").make("get", [id]).await?;
    let on = server(any, "_session_toolsets")
        .part_of("", [session])
        .await?;
    let on = on.item(0).await?;
    let on: Vec<Value> = match on {
        Some(on) => list_of(any, on).await?.field("").await?,
        None => Vec::new(),
    };
    let sets = |name: &str| any.other(&format!("tools.toolsets:{name}"));
    let all = sets("get_all_toolsets").part_of("", ()).await?;
    let names: Vec<String> = any.function("builtins:sorted", [all]).await?;
    let about = each(&sets("get_toolset_info"), &names).await?;
    let about: Vec<Option<Map<String, Value>>> = about.field("").await?;
    let mut rows = Vec::new();
    for (name, about) in names.iter().zip(about) {
        let Some(about) = about.filter(|about| !about.is_empty()) else {
            continue;
        };
        let get = |key: &str| {
            let error = || HermesError::new("builtins:KeyError", key);
            about.get(key).cloned().ok_or_else(error)
        };
        let is_on = on.is_empty() || on.iter().any(|on| on == name);
        let mut row = json!({
            "name": name, "description": get("description")?, "tool_count": get("tool_count")?, "enabled": is_on,
        });
        if has_tools {
            row["tools"] = get("resolved_tools")?;
        }
        rows.push(row);
    }
    Ok(rows.into())
}

/// Reads the tools of each open chat again and tells its clients. The list of the MCP servers is one for the whole
/// program, so this does it for all chats of the profile and not only for the one that asked.
async fn give_tools(
    any: &Live<'_>,
    home: Option<Value>,
    is_same_start: bool,
    note: Option<Live<'_>>,
) -> Step<()> {
    let key = async |home: Value| {
        any.function::<Value>("hermes_constants:hermes_home_key", [home])
            .await
    };
    let wanted = match home {
        Some(home) => Some(key(home).await?),
        None => None,
    };
    let mut open = Vec::new();
    for (id, session) in sessions_of_program(any).await? {
        let Some(agent) = session.make("get", ["agent"]).await? else {
            continue;
        };
        if let Some(wanted) = &wanted {
            let mut home: Value = session.call("get", ["profile_home"]).await?;
            if !is_true(&home) {
                home = server(any, "get_process_hermes_home").call("", ()).await?;
            }
            if key(home).await? != *wanted {
                continue;
            }
        }
        open.push((id, session, agent));
    }
    for (id, session, agent) in open {
        let scope = server(any, "_session_profile_runtime_scope");
        let read = async {
            let app: Option<Value> = agent.known_field("platform").await?;
            let on: Value = server(any, "_load_enabled_toolsets")
                .call("", [app])
                .await?;
            let keep = "agent.onboarding_session:carry_onboarding_toolset";
            let on: Value = any.function(keep, (on, &agent)).await?;
            let off: Value = server(any, "_load_disabled_toolsets").call("", ()).await?;
            let named = json!({
                "enabled_override": on, "disabled_override": off, "quiet_mode": true, "preserve_prefix": is_same_start,
            });
            any.other("agent.tool_snapshot:refresh_agent_mcp_tools")
                .call_named::<Value>("", [&agent], named)
                .await
        };
        if let Err(error) = except(scope.within("", [&session], read).await)? {
            let why = error.text();
            tracing::warn!("Failed to refresh cached agent tools (session {id}): {why}");
        }
        if let Some(note) = &note {
            let (plugin, text): (Value, Value) = (note.value(0).await?, note.value(1).await?);
            let tell = "agent.plugin_live_notes:queue_plugin_notice";
            any.function::<Value>(tell, (&agent, plugin, text)).await?;
        }
        let state: Value = server(any, "_session_info")
            .call("", (&agent, &session))
            .await?;
        server(any, "_emit")
            .call::<Value>("", ("session.info", id, state))
            .await?;
    }
    Ok(())
}

/// Keeps what each plugin says when it starts. `/plugins` shows it.
async fn listen(any: &Live<'_>) -> Step<Value> {
    let manager = any.other("hermes_cli.plugins:get_plugin_manager");
    let manager = manager.part_of("", ()).await?;
    let known = server(any, "_plugin_activation_subscribed");
    let scope: Value = manager.field("scope_key").await?;
    if known.call("__contains__", [&scope]).await? {
        return Ok(Value::Null);
    }
    known.call::<Value>("add", [scope]).await?;
    let tell = any.callback(ON_LOADED, json!({}), &["summaries"]).await?;
    manager.call::<Value>("on_plugin_loaded", [tell]).await?;
    Ok(Value::Null)
}

async fn remember(plugins: &Live<'_>) -> Step<Value> {
    let known = server(plugins, "_plugin_activations");
    for index in 0..plugins.length().await? {
        let Some(plugin) = plugins.item(index).await? else {
            continue;
        };
        for key in ["name", "key"] {
            let name: Value = plugin.call("__getitem__", [key]).await?;
            known.put("", name, &plugin).await?;
        }
    }
    Ok(Value::Null)
}
