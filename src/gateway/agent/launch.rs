//! What a chat keeps from its start, also when the settings change and when the gateway starts again.
//!
//! Hermes: `LocalSessionPolicy` in `gateway/session_policy.py`, and `_settings` in `gateway/session_policy_refresh.py`,
//! which reads the settings of a chat again each time when a client opens it.

use std::path::Path;

use ferrmes_approval::ApprovalConfig;
use ferrmes_tools::{ToolRegistry, resolve_turn_limit};
use ferrmes_yaml::Yaml;
use serde_json::{Map, Value, json};

use super::toolsets::{self, Toolsets};

pub(in crate::gateway) struct Launch {
    tools: Tools,
    /// The most requests of a turn, if the settings do not say it any more.
    limit: Option<i64>,
    /// The person started the chat with `--yolo`.
    is_yolo: bool,
    /// Frozen approval settings for chats begun with `--safe-mode`, `--ignore-user-config`, or by Kanban.
    frozen_approvals: Option<ApprovalConfig>,
}

enum Tools {
    /// They stay as they are, and so do the ones that the settings took away at the start.
    Picked {
        toolsets: Toolsets,
        /// What the client asked for with `--toolsets`. Hermes also has chats that keep their tools without it.
        wanted: Value,
    },
    /// They follow the settings.
    OfSettings {
        /// The chat began in a folder with code, and the person wanted fewer tools there. A file that comes into the
        /// folder later changes nothing.
        is_for_code: bool,
        /// The groups that stand in place of the ones in the settings (`_resolve_enabled_toolsets_for_source`).
        named: Option<Vec<String>>,
    },
}

/// What the settings say for a chat.
pub(in crate::gateway) struct Followed {
    pub(super) toolsets: Toolsets,
    pub(super) limit: i64,
}

impl Launch {
    /// `wanted` is what the client asked for with `--toolsets`, and `folder` the one that it named. The error says what
    /// is wrong with `wanted`.
    pub(super) fn new(
        settings: &Yaml,
        platform: &str,
        wanted: Option<Value>,
        folder: Option<&Path>,
        scratch: &Path,
        is_one_shot: bool,
        registry: &ToolRegistry,
    ) -> Result<Self, String> {
        let tools = match wanted {
            Some(wanted) => Tools::Picked {
                toolsets: Toolsets::picked(settings, platform, &wanted, is_one_shot, registry)?,
                wanted,
            },
            None => Tools::OfSettings {
                is_for_code: folder.is_some_and(|folder| {
                    toolsets::is_for_code(settings, platform, folder, scratch)
                }),
                named: None,
            },
        };
        Ok(Self {
            tools,
            limit: None,
            is_yolo: false,
            frozen_approvals: None,
        })
    }

    /// `policy` is that part of the open record of a chat, from Hermes or from [`Self::to_policy`]. Its form was checked
    /// before.
    pub(super) fn read(policy: &Value, platform: &str, source: &str, is_one_shot: bool) -> Self {
        let object = |name: &str| -> Map<String, Value> {
            let text = policy.get(name).and_then(Value::as_str);
            text.and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_default()
        };
        let is_set = |name: &str| policy.get(name) == Some(&Value::Bool(true));
        let (request, config) = (object("request_json"), Value::Object(object("config_json")));
        // Hermes does not read the settings again for these.
        let has_no_settings = is_set("ignore_user_config")
            || request.get("ignore_user_config") == Some(&Value::Bool(true));
        let is_safe_mode =
            is_set("safe_mode") || request.get("safe_mode") == Some(&Value::Bool(true));
        let is_kanban = source == "kanban"
            || is_set("kanban_worker")
            || request.get("source").and_then(Value::as_str) == Some("kanban");
        let has_editor = policy
            .get("editor_mcp_json")
            .is_some_and(|editor| !editor.is_null());
        let wanted = request.get("toolsets").cloned();
        let tools = if wanted.is_some() || has_no_settings || has_editor {
            let names = policy.get("toolsets").and_then(Value::as_array);
            let names = names.into_iter().flatten().filter_map(Value::as_str);
            Tools::Picked {
                toolsets: Toolsets::saved(
                    names.map(str::to_owned).collect(),
                    platform,
                    &config,
                    is_one_shot,
                ),
                wanted: wanted.unwrap_or_default(),
            }
        } else {
            Tools::OfSettings {
                is_for_code: is_set("coding_posture"),
                named: None,
            }
        };
        let frozen_approvals = (has_no_settings || is_safe_mode || is_kanban).then(|| {
            let yaml = ferrmes_yaml::safe_load(&config.to_string()).unwrap_or(Yaml::Null);
            ApprovalConfig::from_yaml(&yaml)
        });
        Self {
            tools,
            limit: (has_no_settings || request.contains_key("max_turns"))
                .then(|| saved_limit(&config)),
            is_yolo: request.get("yolo") == Some(&Value::Bool(true)),
            frozen_approvals,
        }
    }

    pub(super) fn frozen_approvals(&self) -> Option<&ApprovalConfig> {
        self.frozen_approvals.as_ref()
    }

    /// The same for the open record of a new chat, with the names of Hermes, so that there is one form to read. It has
    /// only what the settings do not give again.
    pub(in crate::gateway) fn to_policy(&self) -> Map<String, Value> {
        let mut policy = Map::new();
        match &self.tools {
            Tools::Picked { toolsets, wanted } => {
                let config = json!({"agent": {"disabled_toolsets": toolsets.disabled}});
                policy.insert("config_json".to_owned(), config.to_string().into());
                let request = json!({ "toolsets": wanted });
                policy.insert("request_json".to_owned(), request.to_string().into());
                policy.insert("toolsets".to_owned(), json!(toolsets.enabled));
            }
            Tools::OfSettings {
                is_for_code: true, ..
            } => {
                policy.insert("coding_posture".to_owned(), true.into());
            }
            Tools::OfSettings {
                is_for_code: false, ..
            } => {}
        }
        policy
    }

    /// The chat gets these groups in place of the ones that the settings name for its app.
    pub(super) fn with_toolsets(mut self, groups: Option<Vec<String>>) -> Self {
        if let Tools::OfSettings { named, .. } = &mut self.tools {
            *named = groups;
        }
        self
    }

    /// `limit` is the most requests of a turn if `agent.max_turns` does not say it.
    pub(super) fn follow(
        &self,
        settings: &Yaml,
        platform: &str,
        limit: Option<&Yaml>,
        is_one_shot: bool,
        registry: &ToolRegistry,
    ) -> Followed {
        Followed {
            toolsets: match &self.tools {
                Tools::Picked { toolsets, .. } => toolsets.clone(),
                Tools::OfSettings { is_for_code, named } => {
                    let named = named.as_deref();
                    Toolsets::of_settings(
                        settings,
                        platform,
                        named,
                        *is_for_code,
                        is_one_shot,
                        registry,
                    )
                }
            },
            limit: self.limit.unwrap_or_else(|| limit_in(settings, limit)),
        }
    }

    pub(in crate::gateway) fn is_yolo(&self) -> bool {
        self.is_yolo
    }
}

fn limit_in(settings: &Yaml, other: Option<&Yaml>) -> i64 {
    let of_agent = settings
        .get("agent")
        .and_then(|agent| agent.get("max_turns"));
    resolve_turn_limit(of_agent.or(other))
}

fn saved_limit(config: &Value) -> i64 {
    let of_agent = config.pointer("/agent/max_turns");
    let limit = of_agent
        .or_else(|| config.get("max_turns"))
        .map(|limit| match limit {
            Value::Null => Yaml::Null,
            Value::Bool(is_on) => Yaml::Bool(*is_on),
            Value::Number(number) => match number.as_f64().filter(|_| number.is_f64()) {
                Some(number) => Yaml::Float(number),
                None => Yaml::Integer(number.to_string()),
            },
            Value::String(text) => Yaml::Text(text.clone()),
            Value::Array(_) => Yaml::List(Vec::new()),
            Value::Object(_) => Yaml::Map(Vec::new()),
        });
    resolve_turn_limit(limit.as_ref())
}
