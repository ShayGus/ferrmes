//! What a terminal shows at the start of a chat: the tools, the skills, the MCP servers, the version, the branch and
//! the project.

mod kept;
mod policy;

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::text,
        step::{Step, except, is_a, new, read, refusal},
    },
    Params,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const KEPT: &[Rule] = kept::RULES;
pub(super) const OF_POLICY: &[Rule] = policy::RULES;

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_local_inventory:_start_update_prefetch",
        |call| {
            let any = Live::name(&call, "hermes_cli.banner:prefetch_update_check");
            start_update_check(&any).await.map(|()| Value::Null)
        }
    ),
    function!("gateway.session_local_inventory:_grouped", |call| {
        let any = Live::name(&call, "tools.schemas:get_toolset_for_tool");
        by_toolset(&any, Live::optional(&call, "tools").as_ref()).await
    }),
    function!(PROJECT, |call| {
        let any = Live::name(&call, "hermes_cli.projects_db:connect_closing");
        project(&any, &call.get("cwd")?).await
    }),
    function!(
        "gateway.session_local_inventory:_session_provider",
        |call| {
            let view = Live::argument(&call, "view");
            provider(&view, Live::optional(&call, "config").as_ref()).await
        }
    ),
    function!(VOLATILE, |call| {
        let any = Live::name(&call, PROJECT);
        now(&any, &call.get("cwd")?).await
    }),
    function!(ALL, |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::optional(&call, "policy");
        let agent = Live::optional(&call, "agent");
        let folder = call.get("cwd")?;
        all(&authority, policy.as_ref(), agent.as_ref(), &folder).await
    }),
    function!("gateway.session_local_inventory:snapshot_info", |call| {
        let authority = Live::argument(&call, "authority");
        let is_open = call.get("live_reconnect")?;
        snapshot(&authority, is_open, call.get("resume")?).await
    })
    .in_step(),
    function!(READ, |call| {
        let authority = Live::argument(&call, "authority");
        read_chat(&authority, &Live::argument(&call, "ref")).await
    }),
    function!("gateway.session_local_inventory:agent_inventory", |call| {
        of_agent(&Live::argument(&call, "agent")).await
    }),
    function!(
        "gateway.session_local_inventory:publish_settled_info",
        |call| {
            let turn = Live::argument(&call, "turn");
            let tell = async {
                if let Some(agent) = Live::optional(&call, "agent") {
                    // The answer is there already, so an error here must not change it.
                    let _is_told = except(show_after(&turn, &agent).await)?;
                }
                Ok(Value::Null)
            };
            tell.await
        }
    ),
];

const ALL: &str = "gateway.session_local_inventory:session_inventory";
const PROJECT: &str = "gateway.session_local_inventory:_project";
const VOLATILE: &str = "gateway.session_local_inventory:volatile_inventory";
const READ: &str = "gateway.session_local_inventory:snapshot_info.<locals>._read_local_and_usage";

/// The first screen asks once if there is a newer version. The answer comes later.
async fn start_update_check(any: &Live<'_>) -> Step<()> {
    let module = any.other("gateway.session_local_inventory:__dict__");
    let name = "_update_prefetch_started";
    if is_true(&module.call("get", [name]).await?) {
        return Ok(());
    }
    module.call::<Value>("__setitem__", (name, true)).await?;
    let ask = "hermes_cli.banner:prefetch_update_check";
    any.function::<Value>(ask, ()).await.map(|_| ())
}

/// The names of these tools.
async fn tool_names(tools: &Live<'_>) -> Step<Vec<Value>> {
    let part = |name: &str, of: Value| {
        let get = new("operator:itemgetter", [name], json!({}));
        new("builtins:map", (get, of), json!({}))
    };
    let names = part("name", part("function", json!(tools)));
    tools.function("builtins:list", [names]).await
}

/// The names of the tools of each group.
async fn by_toolset(any: &Live<'_>, tools: Option<&Live<'_>>) -> Step<Value> {
    let mut groups = Map::new();
    let names = match tools {
        Some(tools) => tool_names(tools).await?,
        None => Vec::new(),
    };
    let find = any.other("tools.schemas:get_toolset_for_tool");
    let found = new("builtins:map", (find, &names), json!({}));
    let found: Vec<Value> = any.function("builtins:list", [found]).await?;
    for (name, group) in names.into_iter().zip(found) {
        let group = if is_true(&group) {
            text(&group)
        } else {
            "other".to_owned()
        };
        let names = groups.entry(group).or_insert_with(|| json!([]));
        if let Value::Array(names) = names {
            names.push(name);
        }
    }
    Ok(groups.into())
}

/// The project that has this folder. A list of projects that cannot be read has none.
async fn project(any: &Live<'_>, folder: &Value) -> Step<Value> {
    if !is_true(folder) || text(folder).trim().is_empty() {
        return Ok(Value::Null);
    }
    let find = async {
        let open = any.other("hermes_cli.projects_db:connect_closing");
        let open = open.open("", (), json!({})).await?;
        let find = async {
            let find = "hermes_cli.projects_db:project_for_path";
            any.made_by(find, (open.object()?, folder)).await
        };
        let found = find.await;
        open.leave(found).await
    };
    let found = match except(find.await)? {
        Ok(found) => found,
        Err(error) => {
            let why = error.text();
            tracing::debug!("failed to resolve project for cwd: {why}");
            return Ok(Value::Null);
        }
    };
    let Some(found) = found else {
        return Ok(Value::Null);
    };
    let names = ["id", "slug", "name", "primary_path"];
    let known: Tuple<Vec<Value>> = read(&found, &names).await?;
    let known = names.map(str::to_owned).into_iter().zip(known.items);
    Ok(known.collect::<Params>().into())
}

/// The name of the provider as a person wrote it.
async fn provider(view: &Live<'_>, config: Option<&Live<'_>>) -> Step<Value> {
    let mut known: Vec<Option<Value>> = Vec::new();
    for name in ["provider", "requested_provider", "base_url", "model"] {
        known.push(view.known_field(name).await?);
    }
    let name = "hermes_cli.runtime_provider_custom:session_provider_identity";
    let named = json!({"config": config});
    view.other(name).call_named("", known, named).await
}

async fn agent_provider(agent: &Live<'_>, config: Option<&Live<'_>>) -> Step<Value> {
    let view = "agent.voice_turn_route:session_runtime_view";
    let view = agent.other(view).part_of("", [agent]).await?;
    provider(&view, config).await
}

/// What can change while the chat stays the same: the branch, the project and a newer version.
async fn now(any: &Live<'_>, folder: &Value) -> Step<Value> {
    let branch = if is_true(folder) {
        any.function("tui_gateway.git_probe:branch", [folder])
            .await?
    } else {
        json!("")
    };
    let project: Value = any.function(PROJECT, [folder]).await?;
    let mut shown = json!({"branch": branch, "project": project});
    let version = async {
        start_update_check(any).await?;
        let behind = any.other("hermes_cli.banner:get_update_result");
        let named = json!({"timeout": 0.5});
        shown["update_behind"] = behind.call_named("", (), named).await?;
        let command = "hermes_cli.config:recommended_update_command";
        shown["update_command"] = any.function(command, ()).await?;
        Ok(())
    };
    let _is_known = except(version.await)?;
    Ok(shown)
}

/// The part of the screen that only a started agent knows.
async fn of_agent(agent: &Live<'_>) -> Step<Value> {
    let mut shown = json!({});
    if let Ok(name) = except(agent_provider(agent, None).await)? {
        shown["provider"] = name;
    }
    let tools = agent.child("tools").await?;
    if let Ok(tools) = except(by_toolset(agent, tools.as_ref()).await)? {
        shown["tools"] = tools;
    }
    prompt_and_size(agent, &mut shown).await?;
    Ok(shown)
}

async fn prompt_and_size(agent: &Live<'_>, shown: &mut Value) -> Step<()> {
    let prompt: Option<Value> = agent.known_field("_cached_system_prompt").await?;
    shown["system_prompt"] = prompt.filter(is_true).unwrap_or_else(|| json!(""));
    let size = "context_compressor.context_length";
    if let Some(size) = agent.known_field(size).await?.filter(is_true) {
        shown["context_length"] = size;
    }
    Ok(())
}

/// The whole start screen. A part that fails stays empty, and the others come anyway.
async fn all(
    authority: &Live<'_>,
    policy: Option<&Live<'_>>,
    agent: Option<&Live<'_>>,
    folder: &Value,
) -> Step<Value> {
    let scope = authority.other("gateway.session_authorities:owner_scope");
    let parts = of_profile(authority, policy, agent);
    let mut shown: Value = scope.within("", [authority], parts).await?;
    let version = async {
        let version = "hermes_cli.version_info:get_version_info";
        let version = authority.other(version).part_of("", ()).await?;
        let version: Value = version.field("base_version").await?;
        let date = authority.other("hermes_cli:__release_date__");
        Ok((version, date.field::<Value>("").await?))
    };
    if let Ok((version, date)) = except(version.await)? {
        shown["version"] = version;
        shown["release_date"] = date;
    }
    let more: Params = authority.function(VOLATILE, [folder]).await?;
    for (name, value) in more {
        shown[name] = value;
    }
    Ok(shown)
}

/// The part of the screen that needs the settings of the profile.
async fn of_profile(
    authority: &Live<'_>,
    policy: Option<&Live<'_>>,
    agent: Option<&Live<'_>>,
) -> Step<Value> {
    let mut shown = json!({
        "tools": {}, "skills": {}, "mcp_servers": [], "version": "", "release_date": "",
        "update_behind": null, "update_command": "", "branch": "", "project": null,
    });
    let config = match policy {
        Some(policy) => {
            let named = json!({"secrets": false});
            Some(policy.part_of_named("config", [authority], named).await?)
        }
        None => None,
    };
    let mut groups = Vec::new();
    if let Some(agent) = agent {
        shown["provider"] = agent_provider(agent, config.as_ref()).await?;
        let tools = agent.child("tools").await?;
        shown["tools"] = by_toolset(agent, tools.as_ref()).await?;
        prompt_and_size(agent, &mut shown).await?;
        if let Some(all) = agent.child("enabled_toolsets").await? {
            groups = agent.function("builtins:list", [all]).await?;
        }
    } else {
        shown["provider"] = json!("");
        if let (Some(policy), Some(config)) = (policy, &config) {
            let of_model: Value = config.call("get", ["model"]).await?;
            shown["provider"] = Some(&of_model["provider"])
                .filter(|name| is_true(name))
                .map_or_else(String::new, text)
                .into();
            let tools = async {
                let (all, tools) = policy::tools(policy, config).await?;
                groups = all;
                by_toolset(policy, Some(&tools)).await
            };
            match except(tools.await)? {
                Ok(tools) => shown["tools"] = tools,
                Err(error) => {
                    let why = error.text();
                    tracing::warn!("session inventory: tool snapshot failed: {why}");
                }
            }
        }
    }
    shown["enabled_toolsets"] = authority.function("builtins:sorted", [&groups]).await?;
    let state = "hermes_cli.banner:compute_toolset_availability";
    if let Ok(state) = except(authority.function(state, [&groups]).await)? {
        shown["tool_availability"] = state;
    }
    // The plain `hermes` also shows warnings, and it has the skills for boards.
    let is_plain = match policy {
        Some(policy) => policy.field::<Value>("source").await? == "cli",
        None => false,
    };
    if let (true, Some(config)) = (is_plain, &config) {
        let warnings = policy::warnings(authority, &groups).await?;
        shown["tool_availability_warnings"] = warnings;
        shown["unknown_toolsets"] = policy::unknown(&groups, config).await?;
    }
    let skills = async {
        if is_plain {
            return policy::skills(authority).await;
        }
        let find = "hermes_cli.banner:get_available_skills";
        authority.function(find, ()).await
    };
    if let Ok(skills) = except(skills.await)? {
        shown["skills"] = skills;
    }
    let servers = "tools.mcp.manager:get_mcp_status";
    if let Ok(servers) = except(authority.function(servers, ()).await)? {
        shown["mcp_servers"] = servers;
    }
    Ok(shown)
}

/// The state of the chat with its start screen. `is_open` is a client that was away for a short time, and `is_old`
/// is a chat that a person opens again.
async fn snapshot(authority: &Live<'_>, is_open: bool, is_old: bool) -> Step<Value> {
    let chat = authority.given("ref");
    let id: Value = chat.field("session_id").await?;
    let Some(live) = authority.make("sessions.get", [&id]).await? else {
        return Err(refusal("not_found"));
    };
    let policy = "gateway.session_policy:policy_for_source";
    let runner = authority.part("runner").await?;
    let source = live.child("source").await?;
    let policy = authority.made_by(policy, (runner, source)).await?;
    let agent = authority.make("agent", [&chat]).await?;
    let thread = authority.other("asyncio:to_thread");
    let known = json!({"authority": authority, "ref": chat, "agent": agent});
    let read = authority.callback(READ, known, &[]).await?;
    let read: Tuple<(Params, Value)> = thread.call("", [read]).await?;
    let (mut info, usage) = read.items;
    let folder = info.get("cwd").cloned().unwrap_or_default();
    let of_screen = kept::Screen {
        authority,
        policy,
        agent,
        folder: folder.clone(),
    };
    let seconds = if is_open { kept::OF_OPEN } else { kept::OF_NEW };
    let (screen, is_kept) = of_screen.get(seconds, is_old).await?;
    if is_kept {
        let args = (authority.other(VOLATILE), folder);
        let fresh = thread.part_of("", args).await?;
        screen.call::<Value>("update", [fresh]).await?;
    }
    if info.get("tool_count").is_none_or(Value::is_null) {
        // The agent has not started yet. These are the tools that it will have.
        let tools: Value = screen.call("get", ["tools"]).await?;
        let groups = tools.as_object().into_iter().flat_map(Map::values);
        let names = groups.filter_map(Value::as_array).map(Vec::len);
        info.insert("tool_count".to_owned(), names.sum::<usize>().into());
    }
    if !usage.is_null() {
        info.insert("usage".to_owned(), usage);
    }
    screen.call::<Value>("update", [info]).await?;
    Ok(json!(screen))
}

/// Reads the chat in another thread. The chat can be deleted at the same time.
async fn read_chat(authority: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let read = async {
        let info = "gateway.session_local:local_session_info";
        let info = authority.made_by(info, (authority, chat)).await?;
        let usage = "gateway.session_usage:snapshot_usage";
        let args = (authority, chat, authority.given("agent"));
        let usage = authority.made_by(usage, args).await?;
        let items = (info, usage);
        Ok(json!(Tuple { items }))
    };
    let error = match read.await {
        Err(error) if is_a(authority, &error, &["builtins:KeyError"]).await? => error,
        read => return read,
    };
    let id: Value = chat.field("session_id").await?;
    if is_true(&authority.call("sessions.__contains__", [id]).await?) {
        return Err(error);
    }
    Err(refusal("not_found"))
}

/// Shows the new state of the chat after an answer.
async fn show_after(turn: &Live<'_>, agent: &Live<'_>) -> Step<()> {
    let owner = turn.part("_approval_owner").await?;
    let Some(authority) = owner.item(0).await? else {
        return Ok(());
    };
    let id: Value = owner.value(1).await?;
    let message: Option<Value> = turn.known_field("_ctx.inbound_message_id").await?;
    let special = authority.other("gateway.session_cli_turn:cli_turn");
    let special = special.part_of("", [message]).await?;
    let is_once = is_true(&special.call("get", ["model_override"]).await?);
    let mut live = None;
    if is_once {
        // The agent of one question had another model. The next question needs a new agent.
        if authority.child("sessions.get").await?.is_some() {
            live = authority.make("sessions.get", [&id]).await?;
        }
        if let Some(live) = &live {
            drop_agent(turn, live).await?;
        }
    }
    let profile: Value = authority.field("profile_id").await?;
    let chat = new(
        "gateway.session_contract:SessionRef",
        (profile, &id),
        json!({}),
    );
    let mut info = of_agent(agent).await?;
    let read = "gateway.session_local:local_session_info";
    let known: Params = authority.function(read, (&authority, chat)).await?;
    for (name, value) in known {
        info[name] = value;
    }
    if let Some(live) = live {
        usual_model(turn, &authority, &live, &mut info).await?;
    }
    turn.call::<Value>("_publish_execution", ("session.info", info))
        .await
        .map(|_| ())
}

async fn drop_agent(turn: &Live<'_>, live: &Live<'_>) -> Step<()> {
    let Some(drop) = turn.child("_runner._evict_cached_agent").await? else {
        return Ok(());
    };
    if !is_true(&turn.function("builtins:callable", [&drop]).await?) {
        return Ok(());
    }
    let work = async {
        let route: Value = live.field("route").await?;
        let named = json!({"release_after_turn": true});
        drop.call_named::<Value>("", [route], named).await
    };
    if let Err(error) = except(work.await)? {
        let why = error.text();
        tracing::debug!("one-turn agent cache drop failed: {why}");
    }
    Ok(())
}

/// The model and the provider that the chat has for its next question.
async fn usual_model(
    turn: &Live<'_>,
    authority: &Live<'_>,
    live: &Live<'_>,
    info: &mut Value,
) -> Step<()> {
    let policy = async {
        let runner = match authority.child("runner").await? {
            Some(runner) => runner,
            None => turn.part("_runner").await?,
        };
        let policy = "gateway.session_policy:policy_for_source";
        let source = live.child("source").await?;
        authority.made_by(policy, (runner, source)).await
    };
    let policy = match except(policy.await)? {
        Ok(policy) => policy,
        Err(error) => {
            let why = error.text();
            tracing::debug!("one-turn policy route unavailable: {why}");
            None
        }
    };
    let Some(policy) = policy else {
        return Ok(());
    };
    let named = json!({"secrets": false});
    let found = policy
        .part_of_named("effective", [authority], named)
        .await?;
    info["model"] = found.value(1).await?;
    if let Some(config) = found.item(0).await? {
        let of_model: Value = config.call("get", ["model"]).await?;
        let name = &of_model["provider"];
        if is_true(name) {
            info["provider"] = name.clone();
        }
    }
    Ok(())
}
