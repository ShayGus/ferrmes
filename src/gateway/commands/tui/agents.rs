//! What a new agent of a terminal gets: its model, its tools, its limits, and the last messages of another chat.

use serde_json::{Map, Value, json};

use super::super::{
    loose::{Items, dict, text, to_text},
    step::{Step, each, except, is_a, new},
};
use crate::gateway::{
    python::{first_letters, number, strip},
    rules::{
        Call, Rule,
        live::Live,
        values::{Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.agent_factory:_env_model_seed", |call| {
        named_model(&settings(&call)).await
    }),
    function!("tui_gateway.agent_factory:_resolve_model", |call| {
        model(&settings(&call)).await
    }),
    function!(
        "tui_gateway.agent_factory:_resolve_session_platform",
        |call| { client(&settings(&call)).await }
    ),
    function!(
        "tui_gateway.agent_factory:_resolve_session_source",
        |call| { source(&settings(&call), call.get("explicit")?).await }
    ),
    function!(
        "tui_gateway.agent_factory:_resolve_agent_platform",
        |call| { source(&settings(&call), call.get("source")?).await }
    ),
    Rule::plain(
        "tui_gateway.agent_factory:_display_mouse_tracking",
        &[],
        |call| Some(mouse(&call.get("display")?).into()),
    ),
    function!("tui_gateway.agent_factory:_load_reasoning_config", |call| {
        let model: Value = call.get("model")?;
        let settings = new(SETTINGS, (), json!({}));
        let read = Live::name(&call, "hermes_constants:resolve_reasoning_config");
        read.call::<Value>("", (settings, model)).await
    }),
    function!("tui_gateway.agent_factory:_gui_surface_toolsets", |call| {
        let client: String = call.get("platform")?;
        let sets = sets_of(&settings(&call), &client).await;
        sets.map(|items| {
            json!(Set {
                items,
                is_frozen: false,
            })
        })
    }),
    function!("tui_gateway.agent_factory:_with_session_toolsets", |call| {
        let sets: Items<String> = call.get("selection")?;
        let client: String = call.get("platform")?;
        with_client(&settings(&call), sets.into_vec(), &client).await
    }),
    function!("tui_gateway.agent_factory:_tui_notice", |call| {
        let note: String = call.get("text")?;
        tell(&settings(&call), &note).await.map(|()| Value::Null)
    }),
    function!(
        "tui_gateway.agent_factory:_resolve_explicit_toolsets",
        |call| {
            let named: Vec<String> = call.get("explicit")?;
            chosen(&Live::argument(&call, "validate_toolset"), named)
                .await
                .map(Choice::into_value)
        }
    ),
    function!("tui_gateway.agent_factory:_load_enabled_toolsets", |call| {
        let client: Option<String> = call.get("platform")?;
        toolsets(&settings(&call), client).await
    }),
    function!(
        "tui_gateway.agent_factory:_load_disabled_toolsets",
        |call| { disabled(&settings(&call)).await }
    ),
    function!("tui_gateway.agent_callbacks:_cfg_max_turns", |call| {
        let config = Live::argument(&call, "cfg");
        most_steps(&config, call.get("default")?).await
    }),
    function!("tui_gateway.agent_callbacks:_load_fallback_model", |call| {
        let settings = new(SETTINGS, (), json!({}));
        let read = Live::name(&call, "hermes_cli.fallback_config:get_fallback_chain");
        read.make("", [settings]).await.map(|chain| json!(chain))
    }),
    Rule::plain(
        "tui_gateway.agent_callbacks:_preview_restart_history",
        &[],
        |call| {
            let messages: Option<Items<Value>> = call.get("messages")?;
            let messages = messages.map_or_default(Items::into_vec);
            // Python cannot read a message that is no dictionary, and gives its own error.
            let messages: Option<Vec<_>> = messages.iter().map(dict).collect();
            let (count, letters) = (call.get("max_messages")?, call.get("max_tool_chars")?);
            Some(last_messages(&messages?, count, letters).into())
        },
    ),
    function!("tui_gateway.methods_config_set:_reasoning_route", |call| {
        route(&settings(&call), Live::optional(&call, "session")).await
    }),
    function!(
        "tui_gateway.methods_complete_helpers:_model_picker_context",
        |call| {
            let agent = Live::optional(&call, "agent");
            choices(&settings(&call), agent.as_ref()).await
        }
    ),
    function!(
        "tui_gateway.session_registry:_main_runtime_from_agent",
        |call| {
            match Live::optional(&call, "agent") {
                Some(agent) => connection(&agent).await,
                None => Ok(Value::Null),
            }
        }
    ),
];

/// The settings as the server reads them. A test puts its own function here.
const SETTINGS: &str = "tui_gateway.server:_load_cfg";

fn settings(call: &Call) -> Live<'_> {
    Live::name(call, SETTINGS)
}

fn server<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}

async fn environment(any: &Live<'_>, name: &str) -> Step<String> {
    let value: Option<String> = any.function("os:environ.get", [name]).await?;
    Ok(value.unwrap_or_default())
}

/// The model that the start of the program named.
async fn named_model(any: &Live<'_>) -> Step<String> {
    let mut model = environment(any, "HERMES_MODEL").await?;
    if model.is_empty() {
        model = environment(any, "HERMES_INFERENCE_MODEL").await?;
    }
    Ok(strip(&model).to_owned())
}

/// The model of a new chat.
async fn model(settings: &Live<'_>) -> Step<Value> {
    let named = named_model(settings).await?;
    if !named.is_empty() {
        return Ok(named.into());
    }
    let config = settings.part_of("", ()).await?;
    let model: Value = config.call("get", ("model", "")).await?;
    if let Some(model) = dict(&model) {
        let model = model.get("default").map_or_default(text);
        return Ok(strip(&model).into());
    }
    if let Some(model) = model.as_str().filter(|model| !model.is_empty()) {
        return Ok(strip(model).into());
    }
    let ask = "hermes_cli.models:get_preferred_silent_default_model";
    if let Ok(model) = except(settings.function(ask, ()).await)? {
        return Ok(model);
    }
    settings
        .other("hermes_cli.models_catalog_static:PREFERRED_SILENT_DEFAULT_MODEL")
        .field("")
        .await
}

/// The program that a new chat belongs to: the terminal, or the Desktop app when that started the server.
async fn client(any: &Live<'_>) -> Step<String> {
    let is_set = async |name: &str| {
        let value = new("os:environ.get", [name], json!({}));
        any.function::<bool>("utils:is_truthy_value", [value]).await
    };
    let is_desktop = is_set("HERMES_DESKTOP").await? && !is_set("HERMES_DESKTOP_TERMINAL").await?;
    Ok(if is_desktop { "desktop" } else { "tui" }.to_owned())
}

async fn source(any: &Live<'_>, named: Option<String>) -> Step<String> {
    match named.filter(|named| !named.is_empty()) {
        Some(named) => Ok(named),
        None => client(any).await,
    }
}

/// What the mouse does in the terminal: `all`, `buttons`, `wheel` or `off`.
fn mouse(display: &Value) -> &'static str {
    let Some(display) = dict(display) else {
        return "all";
    };
    let other = || display.get("tui_mouse").unwrap_or(&Value::Bool(true));
    match display.get("mouse_tracking").unwrap_or_else(other) {
        Value::String(word) => match strip(word).to_lowercase().as_str() {
            "button" | "buttons" | "click" => "buttons",
            "scroll" | "wheel" => "wheel",
            "0" | "false" | "no" | "off" => "off",
            _ => "all",
        },
        Value::Bool(false) => "off",
        value if number(value) == Some(0.0) => "off",
        _ => "all",
    }
}

/// The groups of tools that need the window of this client.
async fn sets_of(any: &Live<'_>, client: &str) -> Step<Vec<String>> {
    if client != "desktop" {
        return Ok(vec!["project".to_owned()]);
    }
    let sets = any.other("tools.toolsets:CLIENT_SURFACE_TOOLSETS");
    any.function("builtins:list", [sets]).await
}

/// The groups with those of the client. The person can turn groups off, but not the window of the Desktop app.
async fn with_client(any: &Live<'_>, mut sets: Vec<String>, client: &str) -> Step<Vec<String>> {
    let mut more = sets_of(any, client).await?;
    more.retain(|name| !sets.contains(name));
    let off = server(any, "_load_disabled_toolsets");
    let off: Option<Vec<String>> = off.call("", ()).await?;
    let off = off.unwrap_or_default();
    more.retain(|name| name == "desktop_ui" || !off.contains(name));
    more.sort();
    more.dedup();
    sets.append(&mut more);
    Ok(sets)
}

async fn in_order(any: &Live<'_>, sets: Vec<String>, client: &str) -> Step<Value> {
    let mut sets = with_client(any, sets, client).await?;
    sets.sort();
    Ok(sets.into())
}

/// A line for the person who started the program.
async fn tell(any: &Live<'_>, note: &str) -> Step<()> {
    let named = json!({"file": any.other("sys:stderr"), "flush": true});
    any.other("builtins:print")
        .call_named("", [note], named)
        .await
}

/// Which groups of tools a person can use.
enum Choice {
    All,
    Only(Vec<String>),
    /// No name was right.
    None,
}

impl Choice {
    fn into_value(self) -> Value {
        match self {
            Self::All => Value::Null,
            Self::Only(sets) => sets.into(),
            Self::None => false.into(),
        }
    }
}

const ALL: [&str; 2] = ["all", "*"];

/// The groups that the start of the program named.
async fn chosen(is_group: &Live<'_>, wanted: Vec<String>) -> Step<Choice> {
    let known = async |names: Vec<String>| {
        let are: Vec<Value> = each(is_group, &names).await?.field("").await?;
        let (known, others): (Vec<_>, Vec<_>) =
            names.into_iter().zip(are).partition(|(_, is)| is_true(is));
        let names = |of: Vec<(String, Value)>| of.into_iter().map(|(name, _)| name).collect();
        Step::Ok((names(known), names(others)))
    };
    let all = wanted.clone();
    let (mut sets, mut others): (Vec<String>, Vec<String>) = known(wanted).await?;
    if !others.is_empty() {
        let find = async {
            let find = "hermes_cli.plugins:discover_plugins";
            is_group.function::<Value>(find, ()).await?;
            known(others.clone()).await
        };
        if let Ok((mut of_plugins, rest)) = except(find.await)? {
            sets.append(&mut of_plugins);
            others = rest;
        }
    }
    if sets.iter().any(|name| ALL.contains(&name.as_str())) {
        let rest: Vec<_> = all
            .into_iter()
            .filter(|name| !ALL.contains(&name.as_str()))
            .collect();
        if !rest.is_empty() {
            let names = rest.join(", ");
            let note =
                "[tui] HERMES_TUI_TOOLSETS=all enables every toolset; ignoring additional entries:";
            tell(is_group, &format!("{note} {names}")).await?;
        }
        return Ok(Choice::All);
    }
    if others.is_empty() {
        return Ok(Choice::Only(sets));
    }
    let (on, off) = except(tool_servers(is_group).await)?.unwrap_or_default();
    let (mut of_servers, others): (Vec<_>, Vec<_>) =
        others.into_iter().partition(|name| on.contains(name));
    let (off, unknown): (Vec<_>, Vec<_>) = others.into_iter().partition(|name| off.contains(name));
    if !unknown.is_empty() {
        let names = unknown.join(", ");
        let note = format!("[tui] ignoring unknown HERMES_TUI_TOOLSETS entries: {names}");
        tell(is_group, &note).await?;
    }
    if !off.is_empty() {
        let names = off.join(", ");
        let note = "[tui] ignoring disabled MCP servers in HERMES_TUI_TOOLSETS";
        let note = format!("{note} (set enabled: true in config.yaml to use): {names}");
        tell(is_group, &note).await?;
    }
    sets.append(&mut of_servers);
    Ok(if sets.is_empty() {
        Choice::None
    } else {
        Choice::Only(sets)
    })
}

/// The names of the tool servers in the settings: those that are on, and those that are off. The servers stay in
/// Python, because they can have keys.
async fn tool_servers(any: &Live<'_>) -> Step<(Vec<String>, Vec<String>)> {
    let config = any
        .other("hermes_cli.config:read_raw_config")
        .part_of("", ())
        .await?;
    let Some(servers) = config.make("get", ["mcp_servers"]).await? else {
        return Ok(Default::default());
    };
    if !servers.is_one_of(&["builtins:dict"]).await? {
        return Ok(Default::default());
    }
    let names: Vec<Value> = any.function("builtins:list", [&servers]).await?;
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for name in names {
        let server = servers.make("get", [&name]).await?;
        let Some(server) = server else { continue };
        if server.is_one_of(&["builtins:dict"]).await? {
            let is_on: Value = any
                .function("tools.mcp.models:mcp_server_enabled", [server])
                .await?;
            let names = if is_true(&is_on) { &mut on } else { &mut off };
            names.push(to_text(&name));
        }
    }
    Ok((on, off))
}

/// The groups of tools of a new chat. `None` means all groups.
async fn toolsets(any: &Live<'_>, client: Option<String>) -> Step<Value> {
    let client = source(any, client).await?;
    let named = environment(any, "HERMES_TUI_TOOLSETS").await?;
    let named: Vec<_> = named
        .split(',')
        .map(strip)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let has_names = !named.is_empty();
    if !has_names {
        let for_code = async {
            let ask = any.other("agent.coding_context:coding_selection");
            let named = json!({"platform": client});
            let sets: Option<Items<String>> = ask.call_named("", (), named).await?;
            match sets {
                Some(sets) => in_order(any, sets.into_vec(), &client).await.map(Some),
                None => Ok(None),
            }
        };
        if let Ok(Some(sets)) = except(for_code.await)? {
            return Ok(sets);
        }
    }
    let mut was_wrong = false;
    if has_names {
        let is_group = any.other("tools.toolsets:validate_toolset");
        // Without the module of the tools nobody can check the names.
        if let Ok(Some(_)) = except(is_group.child("").await)? {
            match chosen(&is_group, named).await? {
                Choice::None => was_wrong = true,
                choice => return Ok(choice.into_value()),
            }
        }
    }
    let of_settings = async {
        let config = any
            .other("hermes_cli.config:load_config")
            .part_of("", ())
            .await?;
        let named = json!({"include_default_mcp_servers": true});
        let sets: Option<Items<String>> = any
            .other("tools.toolsets:_get_platform_tools")
            .call_named("", (&config, "cli"), named)
            .await?;
        if was_wrong {
            let note = "[tui] no valid HERMES_TUI_TOOLSETS entries; using configured CLI toolsets";
            tell(any, note).await?;
        }
        let sets = sets.map_or_default(Items::into_vec);
        if !sets.is_empty() {
            return in_order(any, sets, &client).await;
        }
        let is_saved = "hermes_cli.tools_config:_platform_toolsets_explicitly_saved";
        let is_saved: Value = any.function(is_saved, (&config, "cli")).await?;
        Ok(if is_true(&is_saved) {
            json!([])
        } else {
            Value::Null
        })
    };
    if let Ok(sets) = except(of_settings.await)? {
        return Ok(sets);
    }
    if was_wrong {
        let note = "[tui] no valid HERMES_TUI_TOOLSETS entries and configured CLI toolsets could not be loaded;";
        tell(any, &format!("{note} enabling all toolsets")).await?;
    }
    Ok(Value::Null)
}

/// The groups that the person turned off.
async fn disabled(any: &Live<'_>) -> Step<Option<Vec<String>>> {
    let read = async {
        let config = any.other("hermes_cli.config:load_config");
        let config = config.part_of("", ()).await?;
        let Some(agent) = config.make("get", ["agent"]).await? else {
            return parsed(any, Value::Null).await;
        };
        if !agent.is_true().await? {
            return parsed(any, Value::Null).await;
        }
        parsed(any, agent.call("get", ["disabled_toolsets"]).await?).await
    };
    let sets = except(read.await)?.unwrap_or_default();
    Ok(Some(sets).filter(|sets| !sets.is_empty()))
}

async fn parsed(any: &Live<'_>, sets: Value) -> Step<Vec<String>> {
    let read = "agent.skill_utils:parse_config_string_list";
    let sets: Items<Value> = any.function(read, [sets]).await?;
    Ok(sets.into_vec().iter().map(to_text).collect())
}

/// How many steps an agent can do for one message.
async fn most_steps(config: &Live<'_>, without: Value) -> Step<Value> {
    let limit = config.other("hermes_cli.config:resolve_turn_limit");
    let without = if without.is_null() {
        let first = config.other("hermes_cli.config:DEFAULT_CONFIG");
        let first = new(
            "hermes_cli.config:cfg_get",
            (first, "agent", "max_turns"),
            json!({}),
        );
        limit.call("", [first]).await?
    } else {
        without
    };
    let named = environment(config, "HERMES_TUI_MAX_TURNS").await?;
    let mut most = Value::from(named.as_str());
    if named.is_empty() {
        most = Value::Null;
        if let Some(agent) = config.make("get", ["agent"]).await?
            && agent.is_true().await?
        {
            most = agent.call("get", ["max_turns"]).await?;
        }
        if most.is_null() {
            most = config.call("get", ["max_turns"]).await?;
        }
    }
    if most.is_null() {
        return Ok(without);
    }
    limit
        .call_named("", [most], json!({"default": without}))
        .await
}

/// The last messages of a chat, from the last one of the person on if that is older. A long result of a tool is cut.
fn last_messages(messages: &[&Map<String, Value>], count: usize, letters: usize) -> Vec<Value> {
    let role = |message: &Map<String, Value>| message.get("role").cloned().unwrap_or_default();
    let start = messages.len().saturating_sub(count);
    let of_person = messages.iter().rposition(|message| role(message) == "user");
    let start = of_person.map_or(start, |of_person| of_person.min(start));
    let shown = messages[start..].iter().filter(|message| {
        ["user", "assistant", "tool", "system"]
            .iter()
            .any(|word| role(message) == *word)
    });
    let shown = shown.map(|message| {
        let mut copy = (*message).clone();
        copy.shift_remove("reasoning");
        if role(message) == "tool"
            && let Some(content) = message.get("content").and_then(Value::as_str)
        {
            let length = content.chars().count();
            if length > letters {
                let start = first_letters(content, letters);
                let cut = format!("{start}\n... (truncated, original {length} chars)");
                copy.insert("content".to_owned(), cut.into());
            }
        }
        Value::Object(copy)
    });
    shown.collect()
}

/// Where the model of a chat answers: the company, the model, the address and the kind of the interface.
async fn route(any: &Live<'_>, session: Option<Live<'_>>) -> Step<Value> {
    let get = |map: &Map<String, Value>, name: &str| map.get(name).cloned().unwrap_or_default();
    if let Some(session) = session {
        if let Some(agent) = session.make("get", ["agent"]).await?
            && let Some(model) = agent.known_field::<Value>("model").await?
            && is_true(&model)
        {
            let field = async |name: &str| agent.known_field::<Value>(name).await;
            let items = (
                field("provider").await?,
                model,
                field("base_url").await?,
                field("api_mode").await?,
            );
            return Ok(json!(Tuple { items }));
        }
        let own: Value = session.call("get", ["model_override"]).await?;
        if let Some(own) = dict(&own)
            && own.get("model").is_some_and(is_true)
        {
            let items = ["provider", "model", "base_url", "api_mode"].map(|name| get(own, name));
            return Ok(json!(Tuple { items }));
        }
    }
    let read = async {
        let config = any.other("hermes_cli.config:load_config_readonly");
        let Some(config) = config.make("", ()).await? else {
            return Ok(Value::Null);
        };
        if !config.is_true().await? {
            return Ok(Value::Null);
        }
        config.call("get", ["model"]).await
    };
    let model = match read.await {
        Ok(model) => model,
        Err(error) => {
            if !is_a(any, &error, &["builtins:OSError", "builtins:ValueError"]).await? {
                return Err(error);
            }
            Value::Null
        }
    };
    let none = Map::new();
    let model = if is_true(&model) { model } else { Value::Null };
    let items = match dict(&model) {
        Some(model) => {
            let named = get(model, "default");
            let named = if is_true(&named) {
                named
            } else {
                get(model, "model")
            };
            (
                get(model, "provider"),
                named,
                get(model, "base_url"),
                Value::Null,
            )
        }
        None => (get(&none, ""), model, Value::Null, Value::Null),
    };
    Ok(json!(Tuple { items }))
}

/// What the list of the models needs to know about the chat.
async fn choices(any: &Live<'_>, agent: Option<&Live<'_>>) -> Step<Value> {
    let model = match agent {
        Some(agent) => agent.known_field::<Value>("model").await?,
        None => None,
    };
    let without: Value = if model.is_some_and(|model| is_true(&model)) {
        Value::Null
    } else {
        server(any, "_resolve_model").call("", ()).await?
    };
    let make = any.other("hermes_cli.inventory:session_picker_context");
    let named = json!({"fallback_model": without});
    let context = make.make_named("", [json!(agent)], named).await?;
    Ok(json!(context))
}

/// How an agent reaches its model. The key stays in Python.
async fn connection(agent: &Live<'_>) -> Step<Value> {
    let get = |name: &str| new("builtins:getattr", (agent, name, Value::Null), json!({}));
    let mut found = Map::new();
    for name in [
        "provider",
        "model",
        "base_url",
        "api_key",
        "api_mode",
        "auth_mode",
        "session_id",
    ] {
        if name == "api_key" {
            let Some(key) = agent.child(name).await? else {
                continue;
            };
            if key.is_one_of(&["builtins:str"]).await? {
                let key = key.part_of("strip", ()).await?;
                if key.is_true().await? {
                    found.insert(name.to_owned(), json!(key));
                }
            } else if agent.function("builtins:callable", [&key]).await? {
                found.insert(name.to_owned(), json!(key));
            }
            continue;
        }
        // Another kind of value does not count, and it can be an object that only Python knows.
        let is_text = new(
            "builtins:isinstance",
            (get(name), agent.other("builtins:str")),
            json!({}),
        );
        if !agent.function::<bool>("builtins:bool", [is_text]).await? {
            continue;
        }
        let value: Value = agent.field(name).await?;
        let value = strip(value.as_str().unwrap_or_default()).to_owned();
        if !value.is_empty() {
            found.insert(name.to_owned(), value.into());
        }
    }
    Ok(if found.is_empty() {
        Value::Null
    } else {
        found.into()
    })
}
