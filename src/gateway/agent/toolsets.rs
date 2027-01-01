//! Which tools a chat gets.
//!
//! Hermes: `_resolve_toolsets` in `gateway/session_policy.py` (texts MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
};

use ferrmes_channels::Platform;
use ferrmes_prompt::{CodingContextMode, is_coding_context};
use ferrmes_tools::{
    ToolRegistry, ToolsetFacts, ToolsetRequest, ToolsetResolver, enabled_mcp_server_names,
    parse_config_string_list, select_tool_names, session_disabled_toolsets,
};
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use serde_json::{Map, Value};

use crate::gateway::python_type_name;

/// The default platform of local CLI chats in the settings.
pub(super) const PLATFORM: &str = "cli";

/// The groups of tools of one chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::gateway) struct Toolsets {
    pub(super) enabled: Vec<String>,
    pub(super) disabled: Vec<String>,
}

/// The programs of this computer share the tools of the command line. A chat app has its own.
fn platform_of_tools(platform: &str) -> &str {
    let is_app = Platform::from_name(platform).is_some_and(|app| app != Platform::Local);
    if is_app || platform == "acp" {
        platform
    } else {
        "cli"
    }
}

impl Toolsets {
    /// The groups that the settings name for `platform`, or the ones of `named`. In a chat `for_code`, the person can want
    /// fewer of them (`agent.coding_context: focus`).
    pub(super) fn of_settings(
        config: &Yaml,
        platform: &str,
        named: Option<&[String]>,
        for_code: bool,
        is_one_shot: bool,
        registry: &ToolRegistry,
    ) -> Self {
        let (mut settings, facts) = (config.to_json(), ToolsetFacts::default());
        if let (Some(named), Some(all)) = (named, settings.as_object_mut()) {
            let of_platforms = all.entry("platform_toolsets").or_insert(Value::Null);
            if !of_platforms.is_object() {
                *of_platforms = Value::Object(Map::new());
            }
            of_platforms[platform] = named.into();
        }
        let fewer = for_code.then(|| CodingContextMode::from_config(Some(config)));
        let fewer = fewer.and_then(|mode| {
            let servers = enabled_mcp_server_names(&settings, &facts);
            mode.focus_toolsets(&Vec::from_iter(servers))
        });
        let toolset_platform = platform_of_tools(platform);
        let enabled = fewer.map_or_else(
            || {
                ToolsetResolver::new(&settings, registry, &facts)
                    .platform_toolsets(toolset_platform, true)
            },
            BTreeSet::from_iter,
        );
        Self {
            enabled: enabled.into_iter().collect(),
            disabled: disabled(&settings, platform, is_one_shot),
        }
    }

    /// The groups that the client asked for with `--toolsets`, using `ToolsetResolver::resolve_picked_toolsets`
    /// (including `_unnamed_extension_toolsets`).
    pub(super) fn picked(
        config: &Yaml,
        platform: &str,
        wanted: &Value,
        is_one_shot: bool,
        registry: &ToolRegistry,
    ) -> Result<Self, String> {
        let Value::Array(names) = wanted else {
            let kind = python_type_name(wanted);
            return Err(format!("must be a list of toolset names, got {kind}"));
        };
        let mut list = Vec::with_capacity(names.len());
        for name in names {
            let Some(text) = name.as_str() else {
                let raw = name.to_string();
                return Err(format!(
                    "unknown or invalid toolset name: {}",
                    str_repr(raw.as_str())
                ));
            };
            list.push(text.to_owned());
        }
        let facts = ToolsetFacts::default();
        let settings = config.to_json();
        let resolver = ToolsetResolver::new(&settings, registry, &facts);
        let toolset_platform = platform_of_tools(platform);
        let surface_label = if is_one_shot { "oneshot" } else { platform };
        let enabled = resolver
            .resolve_picked_toolsets(&list, toolset_platform, surface_label)
            .map_err(|refusal| refusal.detail().to_owned())?;
        Ok(Self {
            enabled: enabled.into_iter().collect(),
            disabled: disabled(&settings, platform, is_one_shot),
        })
    }

    /// The groups that the file has for a chat. `config` has the settings of the time when the chat began.
    pub(super) fn saved(
        enabled: Vec<String>,
        platform: &str,
        config: &Value,
        is_one_shot: bool,
    ) -> Self {
        Self {
            enabled,
            disabled: disabled(config, platform, is_one_shot),
        }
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

/// Whether a new chat in this `folder` is one for code that gets fewer tools (`in_focus_workspace` in
/// `agent/coding_context.py`).
pub(super) fn is_for_code(config: &Yaml, platform: &str, folder: &Path, scratch: &Path) -> bool {
    let mode = CodingContextMode::from_config(Some(config));
    let home = std::env::home_dir();
    let is_coding = || is_coding_context(platform, folder, mode, home.as_deref(), Some(scratch));
    mode == CodingContextMode::Focus && is_coding()
}
