//! `/reload-mcp`: a new connection to all servers that give tools to the agent (MCP servers).

use serde_json::{Value, json};

use super::tools::{attributes, or_nothing};
use crate::gateway::{
    access::ask::{Done, except, must},
    busy::partial,
    delivery::objects::translated,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Object, Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._mcp_reload_refresh_cached_agents",
        |call, multiplex: bool, profile: Value, notice: Value| async {
            let run = Live::argument(call, "self");
            let own = multiplex.then_some(&profile);
            if let Err(error) = except(refresh(&run, own, &notice).await)? {
                let error = error.text();
                tracing::debug!("Failed to update cached agent tools after MCP reload: {error}");
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._execute_mcp_reload",
        |call| async {
            let [run, event] = ["self", "event"].map(|name| Live::argument(call, name));
            let has_profiles = match run.child("config").await? {
                Some(settings) => settings.is_on("multiplex_profiles").await?,
                None => false,
            };
            let home = "gateway.run_turn:get_hermes_home_override";
            if has_profiles && !run.other(home).says("", ()).await? {
                let source = event.part("source").await?;
                let home = "_resolve_profile_home_for_source";
                let home: HermesPath = run.call(home, [source]).await?;
                let work = run.call::<Value>("_execute_mcp_reload", [&event]);
                let scope = run.other("gateway.run:_profile_runtime_scope");
                return scope.within("", [home], work).await;
            }
            match except(reload(&run, &event, has_profiles).await)? {
                Ok(text) => Ok(text.into()),
                Err(error) => {
                    let text = error.text();
                    tracing::warn!("MCP reload failed: {text}");
                    let named = json!({"error": error});
                    let text = translated(&run, "gateway.reload_mcp.failed", named).await?;
                    Ok(text.into())
                }
            }
        }
    ),
];

/// Gives the new tools to the agents that wait in memory. Each agent keeps the groups of tools that it began with.
async fn refresh(run: &Live<'_>, profile: Option<&Value>, notice: &Value) -> Done<()> {
    let agents = run.child("_agent_cache").await?;
    let lock = run.child("_agent_cache_lock").await?;
    let (Some(agents), Some(lock)) = (agents, lock) else {
        return Ok(());
    };
    if !agents.is_true().await? {
        return Ok(());
    }
    let own = match profile {
        Some(profile) => {
            let name = "gateway.run_turn:_session_key_namespace";
            Some(run.function::<String>(name, [profile]).await? + ":")
        }
        None => None,
    };
    let work = async {
        let agents = must(agents.make("items", ()).await?)?.items().await?;
        for row in agents {
            let key = str_of(&row.value(0).await?);
            if own.as_ref().is_some_and(|own| !key.starts_with(own)) {
                continue;
            }
            let Some(entry) = row.item(1).await? else {
                continue;
            };
            let class = Object::name("builtins:tuple");
            let is_pair = run.function("builtins:isinstance", (&entry, class)).await?;
            let agent = if is_pair {
                entry.item(0).await?
            } else {
                Some(entry)
            };
            let Some(agent) = agent else {
                continue;
            };
            let refresh = run.other("agent.tool_snapshot:refresh_agent_mcp_tools");
            refresh
                .call_named::<()>("", [&agent], json!({"quiet_mode": true}))
                .await?;
            if is_true(notice) {
                let queue = "agent.plugin_live_notes:queue_plugin_notice";
                run.function::<()>(queue, (agent, "mcp:reconcile", notice))
                    .await?;
            }
        }
        Ok(())
    };
    lock.hold("", work).await
}

/// Disconnects from all servers of the profile and connects again. The text says what changed.
async fn reload(run: &Live<'_>, event: &Live<'_>, has_profiles: bool) -> Done<String> {
    const IN_THREAD: &str = "_run_in_executor_with_context";
    let scope = if has_profiles {
        run.other("tools.registry:registry")
            .make("current_scope_key", ())
            .await?
    } else {
        None
    };
    let servers = async || -> Done<Vec<Value>> {
        let find = "tools.mcp.runtime:visible_mcp_server_names";
        let servers: Value = run.function(find, [&scope]).await?;
        Ok(members(&servers).cloned().unwrap_or_default())
    };
    let old = servers().await?;
    let stop = Object::name("tools.mcp.runtime:shutdown_mcp_servers");
    let stop = partial(run, [stop], json!({"scope": scope})).await?;
    run.call::<()>(IN_THREAD, [stop]).await?;
    run.function::<()>("agent.tool_snapshot:reprobe_tool_availability", ())
        .await?;
    let connect = async {
        let retry = Object::name("tools.mcp.manager:retry_mcp_connections_now");
        run.call::<()>(IN_THREAD, [retry]).await?;
        let find = Object::name("tools.mcp.manager:discover_mcp_tools");
        must(run.make(IN_THREAD, [find]).await?)
    };
    let quietly = run.other("tools.mcp.auth:suppress_interactive_oauth");
    let mut tools = quietly.within("", (), connect).await?;
    let new = servers().await?;
    if scope.is_some() {
        let filter = "tools.mcp.runtime:filter_mcp_tools_for_servers";
        let own = json!({"$set": new});
        tools = must(run.made_by(filter, (tools, own)).await?)?;
    }
    let count = tools.length().await?;
    let sorted = |from: &[Value], is_in_other: bool, other: &[Value]| {
        let names = from.iter();
        let names = names.filter(|name| other.contains(name) == is_in_other);
        let mut names: Vec<_> = names.map(str_of).collect();
        names.sort_unstable();
        names
    };
    let [again, added, removed] = [
        sorted(&new, true, &old),
        sorted(&new, false, &old),
        sorted(&old, false, &new),
    ];
    let say = async |key: &str, named: Value| -> Done<String> {
        translated(run, &format!("gateway.reload_mcp.{key}"), named).await
    };
    let mut lines = vec![say("header", json!({})).await?];
    for (key, names) in [
        ("reconnected", &again),
        ("added", &added),
        ("removed", &removed),
    ] {
        if !names.is_empty() {
            lines.push(say(key, json!({"names": names.join(", ")})).await?);
        }
    }
    let outcome = Object::name("tools.mcp.manager:mcp_reload_outcome");
    let outcome: Tuple<(Value, Value)> = run.call(IN_THREAD, [outcome]).await?;
    let (ready, failed) = outcome.items;
    let is_ready = is_true(&ready) || !new.is_empty();
    if !new.is_empty() {
        let named = json!({"tools": count, "servers": new.len()});
        lines.push(say("tools_available", named).await?);
    }
    if is_true(&failed) {
        let note = "tools.mcp.manager:mcp_reload_unconnected_note";
        lines.push(or_nothing(&run.function(note, (is_ready, failed)).await?));
    } else if !is_ready {
        lines.push(say("none_connected", json!({})).await?);
    }
    let named =
        json!({"added": added, "removed": removed, "restarted": again, "tool_count": count});
    let notice = run.other("tools.mcp.schema:format_mcp_reconcile_notice");
    let notice: Value = notice.call_named("", (), named).await?;
    let source = event.part("source").await?;
    let [profile] = attributes(&source, ["profile"]).await?;
    let refresh = "_mcp_reload_refresh_cached_agents";
    let named = json!({"notice": notice});
    run.call_named::<()>(refresh, (has_profiles, profile), named)
        .await?;
    Ok(lines.join("\n"))
}
