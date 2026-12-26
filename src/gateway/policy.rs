//! Builds the frozen local session policy (`config_json`, `terminal_json`, `toolsets`,
//! `request_json`, and `config_secret_ref`) from `config.yaml` and `.env` for the subset of
//! settings recorded and byte-verified against Hermes v1.0.8:
//! - `model:` as a map (`default`, `provider`, `base_url`, `api_key`, `max_tokens`, `temperature`,
//!   `top_p`, `reasoning_effort`), with an explicit non-`auto` `provider` whenever `base_url` or
//!   `api_key` is set,
//! - `terminal:` keys known to Hermes `build_profile_terminal_scope` plus `.env` `TERMINAL_*`
//!   values without secret fields,
//! - `platform_toolsets` (`cli`/`acp` string lists), `agent.disabled_toolsets`, and `approvals`,
//! - `cli`, `tui`, `gui`, and `acp` sources without launch-time overrides.
//!
//! Any other profile setting (`${NAME}` interpolation, `base_url` without an explicit `provider`,
//! legacy string `model:`, `providers`/`custom_providers`/`fallback_model`/`auxiliary`,
//! `mcp_servers`, secrets outside `model.api_key`, or extra create request fields) writes an
//! unfrozen marker (`{"ferrmes_unfrozen": true}`) that Hermes refuses on open while ferrmes still
//! opens it, until `ferrmes-9ac.4` and Steps 11–12 port full policy, plugin, `/etc/hermes` managed
//! scope, and coding-workspace resolution.

use std::collections::{BTreeSet, HashMap};

use ferrmes_types::{Json, JsonObject};
use indexmap::IndexMap;
use reqwest::Url;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{config::Route, rpc::sort_value};

/// Marker stored inside `policy` when the active profile uses settings outside the subset whose
/// frozen policy is verified against Hermes v1.0.8. Hermes strips unknown keys and refuses it as
/// missing required fields, while ferrmes opens the chat and still enforces owner, origin, route,
/// and lineage checks.
pub(super) const UNFROZEN_POLICY_KEY: &str = "ferrmes_unfrozen";

#[derive(Clone, Debug)]
enum OrderedValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Seq(Vec<OrderedValue>),
    Map(IndexMap<String, OrderedValue>),
}

impl OrderedValue {
    fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text.as_str()),
            _ => None,
        }
    }

    fn as_map(&self) -> Option<&IndexMap<String, Self>> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    fn is_truthy_secret(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) | Self::Int(0) => false,
            Self::Float(n) => *n != 0.0,
            Self::Str(s) => !s.is_empty() && s != "{}" && s != "[]",
            Self::Seq(items) => !items.is_empty(),
            Self::Map(map) => !map.is_empty(),
            Self::Bool(true) | Self::Int(_) => true,
        }
    }

    fn to_json(&self) -> Json {
        match self {
            Self::Null => Json::from(Value::Null),
            Self::Bool(flag) => Json::from(*flag),
            Self::Int(number) => Json::from(*number),
            Self::Float(number) => Json::from(*number),
            Self::Str(text) => Json::from(text.as_str()),
            Self::Seq(items) => items.iter().map(Self::to_json).collect(),
            Self::Map(map) => {
                let mut object = JsonObject::default();
                for (key, value) in map {
                    object.insert(key, value.to_json());
                }
                Json::from(&object)
            }
        }
    }

    fn to_sorted_json(&self) -> Json {
        match self {
            Self::Null => Json::from(Value::Null),
            Self::Bool(flag) => Json::from(*flag),
            Self::Int(number) => Json::from(*number),
            Self::Float(number) => Json::from(*number),
            Self::Str(text) => Json::from(text.as_str()),
            Self::Seq(items) => items.iter().map(Self::to_sorted_json).collect(),
            Self::Map(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let mut object = JsonObject::default();
                for key in keys {
                    if let Some(value) = map.get(key) {
                        object.insert(key, value.to_sorted_json());
                    }
                }
                Json::from(&object)
            }
        }
    }

    fn to_terminal_env_string(&self) -> String {
        match self {
            Self::Null => "None".to_owned(),
            Self::Bool(true) => "True".to_owned(),
            Self::Bool(false) => "False".to_owned(),
            Self::Int(n) => n.to_string(),
            Self::Float(n) => n.to_string(),
            Self::Str(s) => s.clone(),
            Self::Seq(_) | Self::Map(_) => self.to_json().as_str().to_owned(),
        }
    }
}

impl<'de> Deserialize<'de> for OrderedValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OrderedVisitor;

        impl<'de> Visitor<'de> for OrderedVisitor {
            type Value = OrderedValue;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("any YAML or JSON value")
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(OrderedValue::Null)
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(OrderedValue::Null)
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(OrderedValue::Bool(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OrderedValue::Int(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).map_or_else(
                    |_| {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "YAML integer outside i64 falls back to float"
                        )]
                        OrderedValue::Float(v as f64)
                    },
                    OrderedValue::Int,
                ))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(OrderedValue::Float(v))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OrderedValue::Str(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(OrderedValue::Str(v))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(OrderedValue::Seq(items))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = IndexMap::new();
                while let Some((key, value)) = map.next_entry::<OrderedValue, OrderedValue>()? {
                    let key = match key {
                        OrderedValue::Str(s) => s,
                        other => other.to_terminal_env_string(),
                    };
                    entries.insert(key, value);
                }
                Ok(OrderedValue::Map(entries))
            }
        }

        deserializer.deserialize_any(OrderedVisitor)
    }
}

/// Builds the frozen local session policy for the verified Hermes v1.0.8 subset described at the
/// module top, or returns `{"ferrmes_unfrozen": true}` when the profile or request uses settings
/// outside that subset. Propagates YAML parse errors instead of falling back to an empty config.
#[expect(
    clippy::too_many_arguments,
    reason = "policy construction takes the validated creation inputs directly"
)]
pub(super) fn build_local_policy(
    profile_id: &str,
    session_id: &str,
    source: &str,
    cwd: &str,
    route: Option<&Route>,
    request: &Map<String, Value>,
    raw_yaml: &str,
    env_file: &HashMap<String, String>,
) -> Result<Value, serde_saphyr::Error> {
    let mut config_map = parse_config_map(raw_yaml)?;
    let terminal_map = build_terminal_scope(&config_map, env_file, cwd);
    if !supports_frozen_policy(&config_map, &terminal_map, request, source) {
        return Ok(json!({ UNFROZEN_POLICY_KEY: true }));
    }

    let platform = match source {
        "tui" => "tui",
        "gui" => "desktop",
        "acp" => "acp",
        _ => "cli",
    };
    let model = route.map_or(Value::Null, |route| Value::String(route.model.clone()));
    let mut asked = request.clone();
    asked.remove("request_id");
    asked
        .entry("source".to_owned())
        .or_insert_with(|| source.into());
    let request_json = sorted_python_json(&Value::Object(asked));

    let toolsets = resolve_toolsets(&config_map, source);
    let api_key = extract_model_api_key(&mut config_map);
    let config_val = OrderedValue::Map(config_map);
    let terminal_val = OrderedValue::Map(terminal_map);

    let config_json = config_val.to_json().as_str().to_owned();
    let terminal_json = terminal_val.to_json().as_str().to_owned();

    let mut policy = json!({
        "source": source,
        "platform": platform,
        "cwd": cwd,
        "model": model,
        "toolsets": toolsets,
        "config_json": config_json,
        "request_json": request_json,
        "terminal_json": terminal_json,
        "credential_ref": null,
        "config_secret_ref": null,
        "editor_mcp_json": null,
        "kanban_json": null,
        "safe_mode": false,
        "ignore_user_config": false,
        "skills_prompt": null,
        "coding_posture": false,
        "client_env_json": null,
        "client_env_remote": false,
        "client_env_rules_json": null,
        "edit_approval_policy": "ask",
    });

    if let Some(secret) = api_key
        && let Some(model_block) = config_val
            .as_map()
            .and_then(|m| m.get("model"))
            .and_then(OrderedValue::as_map)
    {
        let reference = config_reference(profile_id, session_id, &policy, model_block, &secret);
        policy["config_secret_ref"] = Value::String(reference);
    }

    Ok(policy)
}

fn sorted_python_json(value: &Value) -> String {
    Json::from(sort_value(value)).as_str().to_owned()
}

/// Parses `config.yaml` into an ordered map and drops top-level `null` sections as Hermes
/// `present_sections` does.
fn parse_config_map(raw_yaml: &str) -> Result<IndexMap<String, OrderedValue>, serde_saphyr::Error> {
    if raw_yaml.trim().is_empty() {
        return Ok(IndexMap::new());
    }
    // Use the same YAML options as `config::parse_yaml`: no source snippets (may hold keys),
    // and accept `.nan`/`.inf` as strings so `supports_frozen_policy` can fall back cleanly.
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        reject_unsupported_tags: true,
        non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::AsString,
    };
    let parsed = serde_saphyr::from_str_with_options::<OrderedValue>(raw_yaml, options)?;
    let OrderedValue::Map(raw) = parsed else {
        return Ok(IndexMap::new());
    };
    let mut map = IndexMap::new();
    for (key, value) in raw {
        if !value.is_null() {
            map.insert(key, value);
        }
    }
    Ok(map)
}

/// Whether `config`, `terminal`, `request`, and `source` stay inside the subset whose frozen
/// policy matches Hermes v1.0.8 byte-for-byte.
fn supports_frozen_policy(
    config: &IndexMap<String, OrderedValue>,
    terminal: &IndexMap<String, OrderedValue>,
    request: &Map<String, Value>,
    source: &str,
) -> bool {
    const ALLOWED_SECTIONS: &[&str] = &[
        "model",
        "terminal",
        "platform_toolsets",
        "agent",
        "approvals",
    ];
    const ALLOWED_REQUEST_KEYS: &[&str] = &["request_id", "source", "cwd", "model"];

    if !matches!(source, "cli" | "tui" | "gui" | "acp") {
        return false;
    }
    if !request
        .keys()
        .all(|key| ALLOWED_REQUEST_KEYS.contains(&key.as_str()))
    {
        return false;
    }
    if config
        .keys()
        .any(|key| !ALLOWED_SECTIONS.contains(&key.as_str()))
    {
        return false;
    }
    if config.values().any(contains_env_interpolation)
        || config.keys().any(|key| key.contains("${"))
    {
        return false;
    }
    if !supported_model_section(config.get("model"), request.get("model")) {
        return false;
    }
    if !supported_terminal_section(config.get("terminal")) {
        return false;
    }
    if !supported_platform_toolsets(config.get("platform_toolsets")) {
        return false;
    }
    if !supported_agent_section(config.get("agent")) {
        return false;
    }
    if let Some(approvals) = config.get("approvals")
        && approvals.as_map().is_none()
    {
        return false;
    }
    !has_unsupported_secret(config, terminal)
}

fn contains_env_interpolation(value: &OrderedValue) -> bool {
    match value {
        OrderedValue::Str(text) => text.contains("${"),
        OrderedValue::Seq(items) => items.iter().any(contains_env_interpolation),
        OrderedValue::Map(map) => map
            .iter()
            .any(|(k, v)| k.contains("${") || contains_env_interpolation(v)),
        _ => false,
    }
}

fn supported_model_section(model: Option<&OrderedValue>, request_model: Option<&Value>) -> bool {
    const ALLOWED_MODEL_KEYS: &[&str] = &[
        "default",
        "provider",
        "base_url",
        "api_key",
        "max_tokens",
        "temperature",
        "top_p",
        "reasoning_effort",
    ];
    let Some(model) = model else {
        return request_model.is_none();
    };
    let Some(map) = model.as_map() else {
        return false;
    };
    if map
        .keys()
        .any(|key| !ALLOWED_MODEL_KEYS.contains(&key.as_str()))
    {
        return false;
    }
    if let Some(asked) = request_model {
        let Some(asked) = asked.as_str() else {
            return false;
        };
        if map.get("default").and_then(OrderedValue::as_str) != Some(asked) {
            return false;
        }
    }
    let has_base_url = map
        .get("base_url")
        .and_then(OrderedValue::as_str)
        .is_some_and(|url| !url.trim().is_empty());
    let has_api_key = map
        .get("api_key")
        .is_some_and(OrderedValue::is_truthy_secret);
    if has_base_url || has_api_key {
        let explicit_provider = map
            .get("provider")
            .and_then(OrderedValue::as_str)
            .map(str::trim)
            .is_some_and(|p| !p.is_empty() && !p.eq_ignore_ascii_case("auto"));
        if !explicit_provider {
            return false;
        }
    }
    true
}

fn supported_terminal_section(terminal: Option<&OrderedValue>) -> bool {
    let Some(terminal) = terminal else {
        return true;
    };
    let Some(map) = terminal.as_map() else {
        return false;
    };
    map.keys()
        .all(|key| key == "env_type" || terminal_env_var(key).is_some())
}

fn supported_platform_toolsets(section: Option<&OrderedValue>) -> bool {
    let Some(section) = section else {
        return true;
    };
    let Some(map) = section.as_map() else {
        return false;
    };
    map.iter().all(|(platform, value)| {
        matches!(platform.as_str(), "cli" | "acp")
            && matches!(
                value,
                OrderedValue::Seq(items)
                    if items.iter().all(|item| {
                        item.as_str()
                            .is_some_and(|name| !matches!(name.trim(), "all" | "*"))
                    })
            )
    })
}

fn supported_agent_section(agent: Option<&OrderedValue>) -> bool {
    let Some(agent) = agent else {
        return true;
    };
    let Some(map) = agent.as_map() else {
        return false;
    };
    map.iter().all(|(key, value)| {
        key == "disabled_toolsets"
            && matches!(
                value,
                OrderedValue::Seq(items) if items.iter().all(|item| item.as_str().is_some())
            )
    })
}

fn has_unsupported_secret(
    config: &IndexMap<String, OrderedValue>,
    terminal: &IndexMap<String, OrderedValue>,
) -> bool {
    let config_has_other = config.iter().any(|(section, value)| {
        if section == "model"
            && let Some(map) = value.as_map()
        {
            return map.iter().any(|(key, child)| {
                if key == "api_key" {
                    false
                } else {
                    is_sensitive_key(key) && child.is_truthy_secret() || value_has_secret(child)
                }
            });
        }
        is_sensitive_key(section) && value.is_truthy_secret() || value_has_secret(value)
    });
    let terminal_has_secret = terminal
        .iter()
        .any(|(key, value)| is_sensitive_key(key) && value.is_truthy_secret());
    config_has_other || terminal_has_secret
}

fn value_has_secret(value: &OrderedValue) -> bool {
    match value {
        OrderedValue::Map(map) => map.iter().any(|(key, child)| {
            (is_sensitive_key(key) && child.is_truthy_secret()) || value_has_secret(child)
        }),
        OrderedValue::Seq(items) => items.iter().any(value_has_secret),
        _ => false,
    }
}

/// Builds the complete `TERMINAL_*` map matching `terminal_backends/terminal_scope.py:build_profile_terminal_scope`.
fn build_terminal_scope(
    config: &IndexMap<String, OrderedValue>,
    env_file: &HashMap<String, String>,
    cwd: &str,
) -> IndexMap<String, OrderedValue> {
    const DEFAULTS: [(&str, &str); 36] = [
        ("TERMINAL_SSH_HOST", ""),
        ("TERMINAL_SSH_USER", ""),
        ("TERMINAL_SSH_PORT", "22"),
        ("TERMINAL_SSH_KEY", ""),
        ("TERMINAL_DOCKER_ORPHAN_REAPER", "True"),
        ("TERMINAL_DOCKER_PERSIST_ACROSS_PROCESSES", "True"),
        ("TERMINAL_SANDBOX_DIR", ""),
        ("TERMINAL_LIFETIME_SECONDS", "300"),
        ("TERMINAL_DOCKER_SHARED_CONTAINER_KEY", ""),
        ("TERMINAL_HOME_MODE", "auto"),
        ("TERMINAL_ENV", "local"),
        ("TERMINAL_MODAL_MODE", "auto"),
        ("TERMINAL_DEGRADED_MODE", "warn"),
        ("TERMINAL_TEMP_DIR", ""),
        ("TERMINAL_TIMEOUT", "180"),
        (
            "TERMINAL_DOCKER_IMAGE",
            "nousresearch/hermes-sandbox:desktop",
        ),
        ("TERMINAL_DOCKER_FORWARD_ENV", "[]"),
        ("TERMINAL_DOCKER_ENV", "{}"),
        (
            "TERMINAL_MODAL_IMAGE",
            "nousresearch/hermes-sandbox:desktop",
        ),
        (
            "TERMINAL_DAYTONA_IMAGE",
            "nousresearch/hermes-sandbox:desktop",
        ),
        ("TERMINAL_VERCEL_IMAGE", "vercel/sandbox/universal:latest"),
        ("TERMINAL_VERCEL_RUNTIME", ""),
        ("TERMINAL_CONTAINER_CPU", "1"),
        ("TERMINAL_CONTAINER_MEMORY", "5120"),
        ("TERMINAL_CONTAINER_DISK", "51200"),
        ("TERMINAL_CONTAINER_PERSISTENT", "True"),
        ("TERMINAL_DOCKER_VOLUMES", "[]"),
        ("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE", "False"),
        ("TERMINAL_DOCKER_NETWORK", "True"),
        ("TERMINAL_DOCKER_EXTRA_ARGS", "[]"),
        ("TERMINAL_DOCKER_SHM_SIZE", "1g"),
        ("TERMINAL_DOCKER_RUN_AS_HOST_USER", "False"),
        ("TERMINAL_DOCKER_SNAP_COMPAT", "False"),
        ("TERMINAL_PERSISTENT_SHELL", "True"),
        ("TERMINAL_SSH_SYNC_FILES", "True"),
        ("TERMINAL_SSH_PASSTHROUGH_ENV", "True"),
    ];

    let mut scope: IndexMap<String, OrderedValue> = DEFAULTS
        .into_iter()
        .map(|(k, v)| (k.to_owned(), OrderedValue::Str(v.to_owned())))
        .collect();

    let mut image_pinned = env_file.contains_key("TERMINAL_DOCKER_IMAGE");
    let mut env_keys: Vec<&String> = env_file
        .keys()
        .filter(|k| k.starts_with("TERMINAL_"))
        .collect();
    env_keys.sort();
    for key in env_keys {
        if let Some(value) = env_file.get(key) {
            scope.insert(key.clone(), OrderedValue::Str(value.clone()));
        }
    }

    if let Some(terminal) = config.get("terminal").and_then(OrderedValue::as_map) {
        if terminal.get("docker_image").is_some_and(|v| !v.is_null()) {
            image_pinned = true;
        }
        let has_backend = terminal.contains_key("backend");
        for (cfg_key, value) in terminal {
            let effective_key = if cfg_key == "env_type" && !has_backend {
                "backend"
            } else {
                cfg_key.as_str()
            };
            let Some(env_var) = terminal_env_var(effective_key) else {
                continue;
            };
            if value.is_null() {
                continue;
            }
            let text = value.to_terminal_env_string();
            if effective_key == "cwd" && matches!(text.trim(), "." | "auto" | "cwd") {
                continue;
            }
            scope.insert(env_var.to_owned(), OrderedValue::Str(text));
        }
    }

    scope.insert(
        "TERMINAL_DOCKER_IMAGE_PINNED".to_owned(),
        OrderedValue::Str(if image_pinned { "1" } else { "0" }.to_owned()),
    );
    if terminal_uses_host_cwd(&scope) {
        scope.insert("TERMINAL_CWD".to_owned(), OrderedValue::Str(cwd.to_owned()));
    }
    scope
}

fn terminal_uses_host_cwd(scope: &IndexMap<String, OrderedValue>) -> bool {
    let backend = scope
        .get("TERMINAL_ENV")
        .and_then(OrderedValue::as_str)
        .map_or("local", str::trim);
    let mounts = scope
        .get("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE")
        .and_then(OrderedValue::as_str)
        .is_some_and(|val| {
            matches!(
                val.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        });
    backend.eq_ignore_ascii_case("local") || (backend.eq_ignore_ascii_case("docker") && mounts)
}

fn terminal_env_var(cfg_key: &str) -> Option<&'static str> {
    match cfg_key {
        "backend" => Some("TERMINAL_ENV"),
        "modal_mode" => Some("TERMINAL_MODAL_MODE"),
        "degraded_mode" => Some("TERMINAL_DEGRADED_MODE"),
        "cwd" => Some("TERMINAL_CWD"),
        "temp_dir" => Some("TERMINAL_TEMP_DIR"),
        "timeout" => Some("TERMINAL_TIMEOUT"),
        "lifetime_seconds" => Some("TERMINAL_LIFETIME_SECONDS"),
        "docker_image" => Some("TERMINAL_DOCKER_IMAGE"),
        "docker_forward_env" => Some("TERMINAL_DOCKER_FORWARD_ENV"),
        "modal_image" => Some("TERMINAL_MODAL_IMAGE"),
        "daytona_image" => Some("TERMINAL_DAYTONA_IMAGE"),
        "vercel_runtime" => Some("TERMINAL_VERCEL_RUNTIME"),
        "vercel_image" => Some("TERMINAL_VERCEL_IMAGE"),
        "ssh_host" => Some("TERMINAL_SSH_HOST"),
        "ssh_user" => Some("TERMINAL_SSH_USER"),
        "ssh_port" => Some("TERMINAL_SSH_PORT"),
        "ssh_key" => Some("TERMINAL_SSH_KEY"),
        "ssh_sync_files" => Some("TERMINAL_SSH_SYNC_FILES"),
        "ssh_passthrough_env" => Some("TERMINAL_SSH_PASSTHROUGH_ENV"),
        "container_cpu" => Some("TERMINAL_CONTAINER_CPU"),
        "container_memory" => Some("TERMINAL_CONTAINER_MEMORY"),
        "container_disk" => Some("TERMINAL_CONTAINER_DISK"),
        "container_persistent" => Some("TERMINAL_CONTAINER_PERSISTENT"),
        "docker_volumes" => Some("TERMINAL_DOCKER_VOLUMES"),
        "docker_env" => Some("TERMINAL_DOCKER_ENV"),
        "docker_mount_cwd_to_workspace" => Some("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE"),
        "docker_network" => Some("TERMINAL_DOCKER_NETWORK"),
        "docker_extra_args" => Some("TERMINAL_DOCKER_EXTRA_ARGS"),
        "docker_shm_size" => Some("TERMINAL_DOCKER_SHM_SIZE"),
        "docker_run_as_host_user" => Some("TERMINAL_DOCKER_RUN_AS_HOST_USER"),
        "docker_snap_compat" => Some("TERMINAL_DOCKER_SNAP_COMPAT"),
        "docker_persist_across_processes" => Some("TERMINAL_DOCKER_PERSIST_ACROSS_PROCESSES"),
        "docker_shared_container_key" => Some("TERMINAL_DOCKER_SHARED_CONTAINER_KEY"),
        "docker_orphan_reaper" => Some("TERMINAL_DOCKER_ORPHAN_REAPER"),
        "sandbox_dir" => Some("TERMINAL_SANDBOX_DIR"),
        "persistent_shell" => Some("TERMINAL_PERSISTENT_SHELL"),
        "home_mode" => Some("TERMINAL_HOME_MODE"),
        _ => None,
    }
}

const CLI_DEFAULT_TOOLSETS: &[&str] = &[
    "browser",
    "clarify",
    "code_execution",
    "computer_use",
    "connections",
    "cronjob",
    "delegation",
    "file",
    "image_gen",
    "memory",
    "session_search",
    "skills",
    "terminal",
    "todo",
    "tts",
    "vision",
    "web",
];

const ACP_DEFAULT_TOOLSETS: &[&str] = &[
    "browser",
    "code_execution",
    "connections",
    "delegation",
    "file",
    "hermes-acp",
    "memory",
    "session_search",
    "skills",
    "terminal",
    "todo",
    "vision",
    "web",
];

/// Resolves enabled toolsets for the verified subset (`platform_toolsets`, `agent.disabled_toolsets`,
/// and surface defaults), matching `gateway/session_policy.py:_resolve_toolsets`.
fn resolve_toolsets(config: &IndexMap<String, OrderedValue>, source: &str) -> Vec<String> {
    let platform = if source == "acp" { "acp" } else { "cli" };
    let configured = config
        .get("platform_toolsets")
        .and_then(OrderedValue::as_map)
        .and_then(|map| map.get(platform))
        .and_then(string_seq);

    let raw_names: Vec<String> = configured.unwrap_or_else(|| {
        let defaults = if platform == "acp" {
            ACP_DEFAULT_TOOLSETS
        } else {
            CLI_DEFAULT_TOOLSETS
        };
        defaults.iter().map(|s| (*s).to_owned()).collect()
    });

    let mut enabled: BTreeSet<String> = BTreeSet::new();
    for name in &raw_names {
        match name.as_str() {
            "hermes-cli" | "hermes" => {
                enabled.extend(CLI_DEFAULT_TOOLSETS.iter().map(|s| (*s).to_owned()));
            }
            "hermes-acp" => {
                enabled.extend(ACP_DEFAULT_TOOLSETS.iter().map(|s| (*s).to_owned()));
            }
            other => {
                enabled.insert(other.to_owned());
            }
        }
    }

    let disabled: BTreeSet<String> = config
        .get("agent")
        .and_then(OrderedValue::as_map)
        .and_then(|agent| agent.get("disabled_toolsets"))
        .and_then(string_seq)
        .unwrap_or_default()
        .into_iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    for name in &disabled {
        enabled.remove(name);
    }

    if source == "tui" && !disabled.contains("project") {
        enabled.insert("project".to_owned());
    } else if source == "gui" {
        for name in ["catalog", "desktop_ui", "project"] {
            if name == "desktop_ui" || !disabled.contains(name) {
                enabled.insert(name.to_owned());
            }
        }
    }

    enabled.into_iter().collect()
}

fn string_seq(value: &OrderedValue) -> Option<Vec<String>> {
    let OrderedValue::Seq(items) = value else {
        return None;
    };
    Some(
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
    )
}

fn extract_model_api_key(config: &mut IndexMap<String, OrderedValue>) -> Option<OrderedValue> {
    let OrderedValue::Map(model) = config.get_mut("model")? else {
        return None;
    };
    let slot = model.get_mut("api_key")?;
    if !slot.is_truthy_secret() {
        return None;
    }
    Some(std::mem::replace(slot, OrderedValue::Null))
}

const SECRET_CONFIG_KEYS: &[&str] = &[
    "access_token",
    "api_key",
    "apikey",
    "authorization",
    "bearer",
    "client_secret",
    "id_token",
    "jwt",
    "key",
    "passwd",
    "password",
    "private_key",
    "refresh_token",
    "secret",
    "token",
];

const SECRET_CONTAINERS: &[&str] = &[
    "env",
    "headers",
    "extra_headers",
    "docker_env",
    "docker_extra_args",
    "terminal_docker_env",
    "terminal_docker_extra_args",
];

const SAFE_SECRET_METADATA: &[&str] = &[
    "agent_key_expires_at",
    "agent_key_expires_in",
    "agent_key_id",
    "agent_key_obtained_at",
    "agent_key_reused",
    "client_id",
    "expires_at",
    "expires_at_ms",
    "expires_in",
    "last_error_code",
    "last_error_message",
    "last_error_reason",
    "last_error_reset_at",
    "last_refresh",
    "last_status",
    "last_status_at",
    "scope",
    "secret_fingerprint",
    "secret_source",
    "token_type",
];

const SECRET_PAYLOAD_KEYS: &[&str] = &[
    "access_token",
    "agent_key",
    "api_key",
    "api_token",
    "apikey",
    "auth_token",
    "authorization",
    "bearer_token",
    "client_secret",
    "credential",
    "credentials",
    "id_token",
    "oauth_token",
    "password",
    "private_key",
    "refresh_token",
    "secret",
    "secret_key",
    "session_token",
    "token",
    "tokens",
];

const SECRET_PAYLOAD_SUFFIXES: &[&str] = &[
    "_api_key",
    "_api_token",
    "_access_token",
    "_auth_token",
    "_refresh_token",
    "_bearer_token",
    "_client_secret",
    "_id_token",
    "_oauth_token",
    "_private_key",
    "_session_token",
    "_secret_key",
    "_password",
    "_secret",
    "_token",
    "_key",
];

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if SECRET_CONFIG_KEYS.contains(&lower.as_str()) || SECRET_CONTAINERS.contains(&lower.as_str()) {
        return true;
    }
    let normalized = lower.trim().replace('-', "_");
    if normalized.is_empty() || SAFE_SECRET_METADATA.contains(&normalized.as_str()) {
        return false;
    }
    SECRET_PAYLOAD_KEYS.contains(&normalized.as_str())
        || SECRET_PAYLOAD_SUFFIXES
            .iter()
            .any(|suffix| normalized.ends_with(suffix))
}

/// Computes `profile-config-v1:<json>` for `["model", "api_key"]`, matching
/// `gateway/session_policy_credentials.py:config_reference`.
fn config_reference(
    profile_id: &str,
    session_id: &str,
    policy: &Value,
    model_block: &IndexMap<String, OrderedValue>,
    secret: &OrderedValue,
) -> String {
    let policy_hash = policy_identity(policy);
    let path_val = OrderedValue::Seq(vec![
        OrderedValue::Str("model".to_owned()),
        OrderedValue::Str("api_key".to_owned()),
    ]);
    let digest = model_binding_digest(model_block);
    let fp = secret_fingerprint(secret);
    let mut payload = IndexMap::new();
    payload.insert(
        "bound".to_owned(),
        OrderedValue::Seq(vec![OrderedValue::Seq(vec![
            path_val.clone(),
            OrderedValue::Str(digest),
        ])]),
    );
    payload.insert(
        "entries".to_owned(),
        OrderedValue::Seq(vec![OrderedValue::Seq(vec![
            path_val,
            fp.map_or(OrderedValue::Null, OrderedValue::Str),
        ])]),
    );
    payload.insert("home".to_owned(), OrderedValue::Str(profile_id.to_owned()));
    payload.insert("policy".to_owned(), OrderedValue::Str(policy_hash));
    payload.insert(
        "profile".to_owned(),
        OrderedValue::Str(profile_id.to_owned()),
    );
    payload.insert(
        "session".to_owned(),
        OrderedValue::Str(session_id.to_owned()),
    );
    format!(
        "profile-config-v1:{}",
        OrderedValue::Map(payload).to_sorted_json().as_str()
    )
}

fn policy_identity(policy: &Value) -> String {
    let Some(mut map) = policy.as_object().cloned() else {
        return String::new();
    };
    map.remove("credential_ref");
    map.remove("config_secret_ref");
    if map.get("editor_mcp_json").is_none_or(Value::is_null) {
        map.remove("editor_mcp_json");
    }
    if map.get("coding_posture") != Some(&Value::Bool(true)) {
        map.remove("coding_posture");
    }
    for name in ["client_env_json", "client_env_rules_json"] {
        if map.get(name).is_none_or(Value::is_null) {
            map.remove(name);
        }
    }
    if map.get("client_env_remote") != Some(&Value::Bool(true)) {
        map.remove("client_env_remote");
    }
    if map.get("edit_approval_policy").and_then(Value::as_str) == Some("ask") {
        map.remove("edit_approval_policy");
    }
    sha256_hex(&sorted_python_json(&Value::Object(map)))
}

fn secret_fingerprint(value: &OrderedValue) -> Option<String> {
    let text = match value {
        OrderedValue::Str(s) => s.clone(),
        other => other.to_sorted_json().as_str().to_owned(),
    };
    if text.is_empty() {
        return None;
    }
    let digest = sha256_hex(&text);
    Some(format!("sha256:{}", &digest[..16]))
}

fn model_binding_digest(model_block: &IndexMap<String, OrderedValue>) -> String {
    let mut endpoint = IndexMap::new();
    if let Some(provider) = model_block.get("provider") {
        endpoint.insert("provider".to_owned(), provider.clone());
    }
    if let Some(base_url) = model_block.get("base_url") {
        let normalized = match base_url {
            OrderedValue::Str(url) => OrderedValue::Str(normalize_route_base_url(url)),
            other => other.clone(),
        };
        endpoint.insert("base_url".to_owned(), normalized);
    }
    let resolved_provider = model_block
        .get("provider")
        .and_then(OrderedValue::as_str)
        .map_or("", str::trim)
        .to_ascii_lowercase();
    let resolved_url = model_block
        .get("base_url")
        .and_then(OrderedValue::as_str)
        .map_or("", str::trim);
    endpoint.insert(
        "resolved".to_owned(),
        OrderedValue::Seq(vec![
            OrderedValue::Str(resolved_provider),
            OrderedValue::Str(normalize_route_base_url(resolved_url)),
        ]),
    );
    let payload = OrderedValue::Seq(vec![
        OrderedValue::Seq(vec![
            OrderedValue::Str("model".to_owned()),
            OrderedValue::Str("api_key".to_owned()),
        ]),
        OrderedValue::Map(endpoint),
    ]);
    sha256_hex(payload.to_sorted_json().as_str())
}

fn normalize_route_base_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20) {
        return trimmed.to_owned();
    }
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return trimmed.to_owned();
    };
    parsed.set_fragment(None);
    let mut out = parsed.to_string();
    if parsed.query().is_none() && out.ends_with('/') {
        out.pop();
    }
    out
}

fn sha256_hex(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text.as_bytes()))
}
