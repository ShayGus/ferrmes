//! Which tools a chat gets.
//!
//! Hermes: `_resolve_toolsets` in `gateway/session_policy.py` (texts MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
};

use ferrmes_prompt::{CodingContextMode, resolve_runtime_mode};
use ferrmes_tools::{
    ToolRegistry, ToolsetFacts, ToolsetRequest, ToolsetResolver, enabled_mcp_server_names,
    parse_config_string_list, resolve_toolset, saved_toolset_resolver, select_tool_names,
    session_disabled_toolsets,
};
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use serde_json::{Map, Value};

use crate::gateway::python_type_name;

/// The place of the chats of this computer in the settings.
pub(super) const PLATFORM: &str = "cli";

/// The groups of tools of one chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::gateway) struct Toolsets {
    pub(super) enabled: Vec<String>,
    pub(super) disabled: Vec<String>,
}

impl Toolsets {
    /// `wanted` is what the client asked for with `--toolsets`. The error says what is wrong with it. `folder` is the one
    /// that the client named for the chat.
    pub(super) fn of(
        config: &Yaml,
        wanted: Option<&Value>,
        folder: Option<&Path>,
        is_one_shot: bool,
        registry: &ToolRegistry,
    ) -> Result<Self, String> {
        let facts = ToolsetFacts::default();
        let mut settings = config.to_json();
        let wanted = wanted
            .map(|wanted| checked(wanted, &settings, registry, &facts))
            .transpose()?;
        if let Some(wanted) = &wanted {
            pick(&mut settings, wanted);
        }
        let resolver = ToolsetResolver::new(&settings, registry, &facts);
        let for_code = folder
            .filter(|_| wanted.is_none())
            .and_then(|folder| toolsets_for_code(config, folder, &settings, &facts));
        let enabled = for_code.unwrap_or_else(|| resolver.platform_toolsets(PLATFORM, true));
        if let Some(wanted) = &wanted {
            let tools = |names: &mut dyn Iterator<Item = &String>| -> BTreeSet<String> {
                names
                    .flat_map(|name| resolve_toolset(name, Some(registry)))
                    .collect()
            };
            let missing: Vec<_> = tools(&mut wanted.iter())
                .difference(&tools(&mut enabled.iter()))
                .cloned()
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "not available on this surface: {}",
                    missing.join(", ")
                ));
            }
        }
        Ok(Self {
            enabled: enabled.into_iter().collect(),
            disabled: disabled(&settings, PLATFORM, is_one_shot),
        })
    }

    /// The groups of a new chat on any platform, also on one whose chats ferrmes does not have.
    pub(super) fn on(platform: &str, config: &Yaml, registry: &ToolRegistry) -> Self {
        let (settings, facts) = (config.to_json(), ToolsetFacts::default());
        let resolver = ToolsetResolver::new(&settings, registry, &facts);
        let enabled = resolver.platform_toolsets(platform, true);
        Self {
            enabled: enabled.into_iter().collect(),
            disabled: disabled(&settings, platform, false),
        }
    }

    pub(super) fn request(&self) -> ToolsetRequest<'_> {
        ToolsetRequest {
            enabled: Some(&self.enabled),
            disabled: Some(&self.disabled)
                .filter(|names| !names.is_empty())
                .map(Vec::as_slice),
            is_kanban_worker: false,
        }
    }

    /// The tools that the settings allow, also those that cannot run at the moment.
    pub(super) fn allowed(&self, registry: &ToolRegistry) -> HashSet<String> {
        select_tool_names(self.request(), Some(registry), None)
    }
}

fn disabled(settings: &Value, platform: &str, is_one_shot: bool) -> Vec<String> {
    let names = settings.pointer("/agent/disabled_toolsets");
    let names = names.map_or_else(Vec::new, parse_config_string_list);
    session_disabled_toolsets(&names, platform, is_one_shot)
}

/// The toolsets of a chat in a folder with code, if the person wants fewer tools there (`agent.coding_context: focus`).
fn toolsets_for_code(
    config: &Yaml,
    folder: &Path,
    settings: &Value,
    facts: &ToolsetFacts,
) -> Option<BTreeSet<String>> {
    let mode = CodingContextMode::from_config(Some(config));
    if mode != CodingContextMode::Focus {
        return None;
    }
    let mode = resolve_runtime_mode(
        PLATFORM,
        folder,
        mode,
        None,
        "",
        std::env::home_dir().as_deref(),
        Some(&std::env::temp_dir()),
    );
    let servers: Vec<_> = enabled_mcp_server_names(settings, facts)
        .into_iter()
        .collect();
    let toolsets = mode.toolset_selection(&servers)?;
    Some(toolsets.into_iter().collect())
}

fn checked(
    wanted: &Value,
    settings: &Value,
    registry: &ToolRegistry,
    facts: &ToolsetFacts,
) -> Result<Vec<String>, String> {
    let Value::Array(names) = wanted else {
        let kind = python_type_name(wanted);
        return Err(format!("must be a list of toolset names, got {kind}"));
    };
    let is_known = saved_toolset_resolver(settings, registry, facts);
    let servers = settings.get("mcp_servers").and_then(Value::as_object);
    let enabled = enabled_mcp_server_names(settings, facts);
    let mut checked = Vec::with_capacity(names.len());
    for name in names {
        let Some(name) = name.as_str().filter(|name| is_known(name)) else {
            let shown = name.as_str().map_or_else(|| name.to_string(), str_repr);
            return Err(format!("unknown or invalid toolset name: {shown}"));
        };
        if let Some(servers) = servers {
            let server = name
                .strip_prefix("mcp-")
                .filter(|_| !servers.contains_key(name))
                .unwrap_or(name);
            if let Some(server_settings) = servers.get(server)
                && !enabled.contains(server)
            {
                let why = if server_settings.is_object() {
                    "is disabled in config"
                } else {
                    "has no usable config entry"
                };
                return Err(format!("MCP server {} {why}", str_repr(server)));
            }
        }
        if name == "desktop_ui" {
            return Err("desktop_ui is only available on the Desktop, not on cli".to_owned());
        }
        checked.push(name.to_owned());
    }
    Ok(checked)
}

/// A pick of the client counts instead of the setting for this chat.
fn pick(settings: &mut Value, wanted: &[String]) {
    if !settings.is_object() {
        *settings = Value::Object(Map::new());
    }
    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    let platforms = settings
        .entry("platform_toolsets")
        .or_insert_with(|| Value::Object(Map::new()));
    if !platforms.is_object() {
        *platforms = Value::Object(Map::new());
    }
    if let Some(platforms) = platforms.as_object_mut() {
        let names = wanted.iter().cloned().map(Value::String).collect();
        platforms.insert(PLATFORM.to_owned(), Value::Array(names));
    }
}
