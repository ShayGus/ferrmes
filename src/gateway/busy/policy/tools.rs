//! The tools of a chat: what the client asked for, or what the profile gives to this kind of client.

use std::collections::{BTreeSet, HashSet};

use serde_json::{Value, json};

use super::{Config, Settings, part, part_mut, refuse, surface};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    busy::{Step, made},
    commands::step::except,
    python::{class_name, is_true, quoted, repr},
    rules::{
        Rule,
        live::Live,
        macros::{answer, flow, for_python},
        values::{Plain, Set},
    },
};

const TOOLS: &str = "tools.toolsets:";

type Names = BTreeSet<String>;

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    Rule::flow("gateway.session_policy:_resolve_toolsets", &[], |call| {
        Box::pin(async move {
            let Plain(Value::Object(params)) = call.get("params")? else {
                return None;
            };
            let Plain(Value::Object(mut config)) = call.get("config")? else {
                return None;
            };
            let source: String = call.get("source")?;
            let of = Kind {
                source: &source,
                is_safe: call.get("safe_mode")?,
                is_coding: call.get("coding_posture")?,
                is_bare: call.get("bypass")?,
            };
            let near = Live::argument(&call, "config");
            let chosen = choose(&near, params.get("toolsets"), &mut config, of).await;
            let chosen = chosen.map(|names| Set {
                items: names.into_iter().collect::<Vec<_>>(),
                is_frozen: false,
            });
            Some(answer(chosen)?.changes("config", json!(Plain(Value::Object(config)))))
        })
    })
    .in_step(),
    flow!(
        "gateway.session_policy:_unnamed_extension_toolsets",
        |call, explicit: Vec<String>, requested: Set<String>, config: Plain| async {
            let Value::Object(config) = config.0 else {
                return Err(for_python());
            };
            let wanted = requested.items.into_iter().collect();
            let near = Live::argument(call, "config");
            let items = not_named(&near, &explicit, &wanted, &config)
                .await?
                .into_iter()
                .collect::<Vec<_>>();
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.session_policy:_in_coding_workspace",
        |call, config: Plain, source: String, cwd: String| async {
            is_coding(&Live::argument(call, "config"), &config.0, &source, &cwd).await
        }
    ),
    flow!(
        "gateway.session_policy:policy_turn_toolsets",
        |call| async {
            let policy = Live::argument(call, "policy");
            let tools: Value = policy
                .call("current_toolsets", [policy.given("config")])
                .await?;
            let tools = made("builtins:list", &[tools]);
            let store = match policy.given_or_none("authority") {
                Some(owner) => Some(super::storage(&owner).await?),
                None => None,
            };
            let known = (tools, &store, policy.given_or_none("session_id"));
            let add = policy.other("agent.onboarding_session:onboarding_chat_toolsets");
            add.call_named::<Value>("", known, json!({"persistence": store}))
                .await
        }
    ),
];

/// What decides about the tools, besides the settings and the wish of the client.
#[derive(Clone, Copy)]
pub(super) struct Kind<'a> {
    pub(super) source: &'a str,
    /// The chat runs without the parts that the person added.
    pub(super) is_safe: bool,
    /// The chat is about the code in its folder.
    pub(super) is_coding: bool,
    /// The chat does not read the settings of the profile.
    pub(super) is_bare: bool,
}

impl<'a> From<&'a Settings> for Kind<'a> {
    fn from(settings: &'a Settings) -> Self {
        Self {
            source: &settings.source,
            is_safe: settings.safe_mode,
            is_coding: settings.coding_posture,
            is_bare: false,
        }
    }
}

async fn names(near: &Live<'_>, function: &str, args: Value) -> Step<Names> {
    let list = made(
        "builtins:list",
        &[made(&format!("{TOOLS}{function}"), &args)],
    );
    let list: Vec<String> = near.function("builtins:list", [list]).await?;
    Ok(list.into_iter().collect())
}

/// All tools behind these names.
async fn tools_of(
    near: &Live<'_>,
    sets: impl IntoIterator<Item = &String>,
    own_only: bool,
) -> Step<Names> {
    let calls: Vec<_> = sets
        .into_iter()
        .map(|name| {
            let named = if own_only {
                json!({"include_registry": false})
            } else {
                json!({})
            };
            json!({(NEW.as_str()): format!("{TOOLS}resolve_toolset"), "args": [name], "named": named})
        })
        .collect();
    let lists = made("itertools:chain.from_iterable", &[calls]);
    let tools: Vec<String> = near.function("builtins:list", [lists]).await?;
    Ok(tools.into_iter().collect())
}

/// The tool servers of the settings that are on.
pub(super) async fn servers_on(near: &Live<'_>, config: &Config) -> Step<Names> {
    names(
        near,
        "enabled_mcp_server_names",
        json!([Plain(json!(config))]),
    )
    .await
}

/// The tools of a chat. A wish of the client goes into the settings.
pub(super) async fn choose(
    near: &Live<'_>,
    wish: Option<&Value>,
    config: &mut Config,
    of: Kind<'_>,
) -> Step<Names> {
    let platform = if of.source == "acp" { "acp" } else { "cli" };
    let mut wanted = None;
    if let Some(wish) = wish {
        let list = check(near, wish, config, of).await?;
        part_mut(config, "platform_toolsets")?.insert(platform.to_owned(), json!(list));
        wanted = Some(list);
    }
    let mut enabled = None;
    if wanted.is_none() && of.is_coding {
        let focus = "agent.coding_context:focus_toolsets";
        let focus: Value = near.function(focus, [Plain(json!(config))]).await?;
        if !focus.is_null() {
            let list: Vec<String> = near.function("builtins:list", [focus]).await?;
            enabled = Some(list.into_iter().collect());
        }
    }
    let mut enabled = match enabled {
        Some(enabled) => enabled,
        None => {
            names(
                near,
                "_get_platform_tools",
                json!([Plain(json!(config)), platform]),
            )
            .await?
        }
    };
    if let Some(wanted) = wanted {
        keep_wanted(near, &wanted, config, &mut enabled).await?;
    } else if ["tui", "gui"].contains(&of.source) {
        let off = part(config, "agent").and_then(|agent| agent.get("disabled_toolsets"));
        let off: Vec<String> = near
            .function("agent.skill_utils:parse_config_string_list", [off])
            .await?;
        let own: Names = if of.source == "gui" {
            let own = near.other(&format!("{TOOLS}CLIENT_SURFACE_TOOLSETS"));
            near.function::<Vec<String>>("builtins:list", [own])
                .await?
                .into_iter()
                .collect()
        } else {
            Names::from(["project".to_owned()])
        };
        enabled.extend(
            own.into_iter()
                .filter(|name| name == "desktop_ui" || !off.contains(name)),
        );
    }
    if of.is_safe {
        let added = names(near, "_get_plugin_toolset_keys", json!([])).await?;
        enabled.retain(|name| !added.contains(name));
    }
    Ok(enabled)
}

/// The tools that a client asked for, if all of them exist and are on.
async fn check(near: &Live<'_>, wish: &Value, config: &Config, of: Kind<'_>) -> Step<Vec<String>> {
    let Value::Array(wish) = wish else {
        return refuse(
            "toolsets",
            format!("must be a list of toolset names, got {}", class_name(wish)),
        );
    };
    // A server that is not connected yet is no mistake. A chat without a profile knows only what runs now.
    let known = if of.is_bare {
        near.other(&format!("{TOOLS}validate_toolset"))
    } else {
        near.other("hermes_cli.toolset_validation:saved_toolset_resolver")
            .part_of("", [Plain(json!(config))])
            .await?
    };
    let empty = Config::new();
    let servers = part(config, "mcp_servers").unwrap_or(&empty);
    let on = if servers.is_empty() {
        Names::new()
    } else {
        servers_on(near, config).await?
    };
    let mut list = Vec::new();
    for name in wish {
        let is_known = match name.as_str() {
            Some(name) => is_true(&known.call::<Value>("", [name]).await?),
            None => false,
        };
        let Some(name) = name.as_str().filter(|_| is_known) else {
            return refuse(
                "toolsets",
                format!("unknown or invalid toolset name: {}", repr(name)),
            );
        };
        let server = server_name(servers.keys(), name);
        if let Some(entry) = servers.get(server)
            && !on.contains(server)
        {
            // Else the chat would get all other servers.
            let why = if entry.is_object() {
                "is disabled in config"
            } else {
                "has no usable config entry"
            };
            return refuse("toolsets", format!("MCP server {} {why}", quoted(server)));
        }
        list.push(name.to_owned());
    }
    if list.iter().any(|name| name == "desktop_ui") && of.source != "gui" {
        return refuse(
            "toolsets",
            format!(
                "desktop_ui is only available on the Desktop, not on {}",
                of.source
            ),
        );
    }
    Ok(list)
}

/// The server that a name means: `mcp-name` is another way to write `name`.
pub(super) fn server_name<'a>(
    mut servers: impl Iterator<Item = &'a String>,
    name: &'a str,
) -> &'a str {
    match name.strip_prefix("mcp-") {
        Some(short) if !servers.any(|server| server == name) => short,
        _ => name,
    }
}

/// Takes the tools out that the client did not name, and refuses when a named one is not there.
async fn keep_wanted(
    near: &Live<'_>,
    wanted: &[String],
    config: &Config,
    enabled: &mut Names,
) -> Step<()> {
    let tools = tools_of(near, wanted, false).await?;
    let extra = not_named(near, wanted, &tools, config).await?;
    let dropped: Names = enabled.intersection(&extra).cloned().collect();
    enabled.retain(|name| !dropped.contains(name));
    let there = tools_of(near, &*enabled, false).await?;
    let missing: HashSet<_> = tools.difference(&there).collect();
    // A server or a plugin can have the name of a tool set of Hermes. The set of Hermes stays when the client needs it.
    let own: Names = names(near, "TOOLSETS.keys", json!([])).await?;
    for name in dropped.intersection(&own) {
        let set = tools_of(near, [name], true).await?;
        if set.iter().any(|tool| missing.contains(tool)) && set.is_subset(&tools) {
            enabled.insert(name.clone());
        }
    }
    let there = tools_of(near, &*enabled, false).await?;
    let missing: Vec<_> = tools.difference(&there).map(String::as_str).collect();
    if missing.is_empty() {
        return Ok(());
    }
    refuse(
        "toolsets",
        format!("not available on this surface: {}", missing.join(", ")),
    )
}

/// The plugins and the tool servers that the client did not name. Hermes adds them to each chat, but a client with a
/// list wants only its list.
async fn not_named(
    near: &Live<'_>,
    wanted: &[String],
    tools: &Names,
    config: &Config,
) -> Step<Names> {
    if wanted.iter().any(|name| name == "all" || name == "*") {
        return Ok(Names::new());
    }
    let empty = Config::new();
    let servers = part(config, "mcp_servers").unwrap_or(&empty);
    let added = names(near, "_get_plugin_toolset_keys", json!([])).await?;
    let mut extra = servers_on(near, config).await?;
    extra.extend(added.iter().cloned());
    for name in wanted {
        extra.remove(name);
        extra.remove(server_name(servers.keys(), name));
    }
    // A plugin can have the name of a tool set of Hermes. The name alone must not bring more tools.
    let own = names(near, "TOOLSETS.keys", json!([])).await?;
    for name in added.intersection(&own) {
        if tools_of(near, [name], false).await?.is_subset(tools) {
            extra.remove(name);
        }
    }
    Ok(extra)
}

/// Whether the folder makes this a chat about code. When nobody can say it, the profile decides about the tools.
pub(super) async fn is_coding(
    near: &Live<'_>,
    config: &Value,
    source: &str,
    folder: &str,
) -> Step<bool> {
    let check = near.other("agent.coding_context:in_focus_workspace");
    let named =
        json!({"platform": surface(source), "cwd": folder, "config": Plain(config.clone())});
    match except(check.call_named::<bool>("", (), named).await)? {
        Ok(is_coding) => Ok(is_coding),
        Err(error) => {
            let error = error.text();
            tracing::debug!(
                "coding posture detection failed for {folder}; keeping the profile default: {error}"
            );
            Ok(false)
        }
    }
}
