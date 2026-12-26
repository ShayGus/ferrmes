//! Builds the frozen local session policy (`config_json`, `terminal_json`, `toolsets`,
//! `request_json`, and `config_secret_ref`) from `config.yaml` and `.env`, matching Hermes v1.0.8
//! (`gateway/session_policy.py`, `gateway/session_policy_credentials.py`,
//! `terminal_backends/terminal_scope.py`, and `tools/toolsets.py`).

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

use super::config::Route;

/// The frozen policy object stored inside a local session receipt.
pub(super) struct BuiltPolicy {
    pub(super) value: Value,
}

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

#[derive(Clone, Debug)]
enum PathKey {
    None,
    Str(String),
    Idx(usize),
}

impl PathKey {
    fn to_ordered(&self) -> OrderedValue {
        match self {
            Self::None => OrderedValue::Null,
            Self::Str(s) => OrderedValue::Str(s.clone()),
            Self::Idx(i) =>
            {
                #[expect(clippy::cast_possible_wrap, reason = "config array index fits in i64")]
                OrderedValue::Int(*i as i64)
            }
        }
    }
}

/// Builds the frozen local session policy object matching Hermes `build_policy` + `config_reference`.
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
) -> BuiltPolicy {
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

    let mut config_map = parse_config_map(raw_yaml);
    let toolsets = resolve_toolsets(&config_map, source);
    let mut terminal_map = build_terminal_scope(&config_map, env_file, cwd);

    let mut secrets = Vec::new();
    let mut config_val = OrderedValue::Map(std::mem::take(&mut config_map));
    extract_config_secrets(&mut config_val, &mut secrets, &[]);
    let mut terminal_val = OrderedValue::Map(std::mem::take(&mut terminal_map));
    extract_config_secrets(&mut terminal_val, &mut secrets, &[PathKey::None]);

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

    if !secrets.is_empty() {
        let reference = config_reference(profile_id, session_id, &policy, &config_val, &secrets);
        policy["config_secret_ref"] = Value::String(reference);
    }

    BuiltPolicy { value: policy }
}

fn sorted_python_json(value: &Value) -> String {
    Json::from(sort_json_value(value)).as_str().to_owned()
}

fn sort_json_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            let mut sorted = Map::new();
            for key in keys {
                if let Some(item) = map.get(&key) {
                    sorted.insert(key, sort_json_value(item));
                }
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_json_value).collect()),
        other => other.clone(),
    }
}

/// Parses `config.yaml` into an ordered map and applies Hermes `present_sections`.
fn parse_config_map(raw_yaml: &str) -> IndexMap<String, OrderedValue> {
    if raw_yaml.trim().is_empty() {
        return IndexMap::new();
    }
    let Ok(OrderedValue::Map(raw)) = serde_saphyr::from_str::<OrderedValue>(raw_yaml) else {
        return IndexMap::new();
    };
    let mut map = IndexMap::new();
    for (key, value) in raw {
        if value.is_null() {
            continue;
        }
        if key == "model"
            && let OrderedValue::Str(text) = &value
        {
            let mut model_map = IndexMap::new();
            if !text.trim().is_empty() {
                model_map.insert("default".to_owned(), OrderedValue::Str(text.clone()));
            }
            map.insert(key, OrderedValue::Map(model_map));
            continue;
        }
        map.insert(key, value);
    }
    map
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

/// Resolves enabled toolsets from `config.yaml` (`platform_toolsets`, `mcp_servers`,
/// `agent.disabled_toolsets`, and surface defaults) matching `gateway/session_policy.py:_resolve_toolsets`.
fn resolve_toolsets(config: &IndexMap<String, OrderedValue>, source: &str) -> Vec<String> {
    let platform = if source == "acp" { "acp" } else { "cli" };
    let configured = config
        .get("platform_toolsets")
        .and_then(OrderedValue::as_map)
        .and_then(|map| map.get(platform))
        .and_then(string_list);

    let explicitly_configured = configured.is_some();
    let raw_names: Vec<String> = configured.unwrap_or_else(|| {
        if platform == "acp" {
            ACP_DEFAULT_TOOLSETS
                .iter()
                .map(|s| (*s).to_owned())
                .collect()
        } else {
            CLI_DEFAULT_TOOLSETS
                .iter()
                .map(|s| (*s).to_owned())
                .collect()
        }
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

    if !(explicitly_configured && raw_names.is_empty())
        && let Some(mcp) = config.get("mcp_servers").and_then(OrderedValue::as_map)
    {
        for (name, entry) in mcp {
            if let Some(server) = entry.as_map()
                && !matches!(server.get("enabled"), Some(OrderedValue::Bool(false)))
            {
                enabled.insert(name.clone());
            }
        }
    }

    if !explicitly_configured
        && config
            .get("toolsets")
            .and_then(string_list)
            .is_some_and(|list| list.iter().any(|item| item == "kanban"))
    {
        enabled.insert("kanban".to_owned());
    }

    let disabled: BTreeSet<String> = config
        .get("agent")
        .and_then(OrderedValue::as_map)
        .and_then(|agent| agent.get("disabled_toolsets"))
        .and_then(string_list)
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

fn string_list(value: &OrderedValue) -> Option<Vec<String>> {
    match value {
        OrderedValue::Seq(items) => Some(
            items
                .iter()
                .map(OrderedValue::to_terminal_env_string)
                .collect(),
        ),
        OrderedValue::Str(text) => {
            let trimmed = text.trim();
            if trimmed.starts_with('[')
                && let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed)
            {
                return Some(
                    items
                        .into_iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                );
            }
            (!trimmed.is_empty()).then(|| vec![trimmed.to_owned()])
        }
        _ => None,
    }
}

/// Extracts sensitive keys in insertion order, matching `gateway/session_policy.py:_extract_config_secrets`.
fn extract_config_secrets(
    value: &mut OrderedValue,
    secrets: &mut Vec<(Vec<PathKey>, OrderedValue)>,
    path: &[PathKey],
) {
    match value {
        OrderedValue::Map(map) => {
            for (key, child) in map.iter_mut() {
                let mut child_path = path.to_vec();
                child_path.push(PathKey::Str(key.clone()));
                if is_sensitive_key(key) && child.is_truthy_secret() {
                    let extracted = std::mem::replace(child, OrderedValue::Null);
                    secrets.push((child_path, extracted));
                } else {
                    extract_config_secrets(child, secrets, &child_path);
                }
            }
        }
        OrderedValue::Seq(items) => {
            for (idx, child) in items.iter_mut().enumerate() {
                let mut child_path = path.to_vec();
                child_path.push(PathKey::Idx(idx));
                extract_config_secrets(child, secrets, &child_path);
            }
        }
        _ => {}
    }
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

/// Computes `profile-config-v1:<json>` matching `gateway/session_policy_credentials.py:config_reference`.
fn config_reference(
    profile_id: &str,
    session_id: &str,
    policy: &Value,
    config: &OrderedValue,
    secrets: &[(Vec<PathKey>, OrderedValue)],
) -> String {
    let policy_hash = policy_identity(policy);
    let mut bound = Vec::with_capacity(secrets.len());
    let mut entries = Vec::with_capacity(secrets.len());
    for (path, value) in secrets {
        let path_val = OrderedValue::Seq(path.iter().map(PathKey::to_ordered).collect());
        let digest = binding_digest(config, path);
        bound.push(OrderedValue::Seq(vec![
            path_val.clone(),
            OrderedValue::Str(digest),
        ]));
        let fp = secret_fingerprint(value);
        entries.push(OrderedValue::Seq(vec![
            path_val,
            fp.map_or(OrderedValue::Null, OrderedValue::Str),
        ]));
    }
    let mut payload = IndexMap::new();
    payload.insert("bound".to_owned(), OrderedValue::Seq(bound));
    payload.insert("entries".to_owned(), OrderedValue::Seq(entries));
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

fn binding_digest(config: &OrderedValue, path: &[PathKey]) -> String {
    const ENDPOINT_KEYS: &[&str] = &[
        "provider", "base_url", "api", "url", "command", "args", "api_mode",
    ];
    const URL_KEYS: &[&str] = &["base_url", "api", "url"];

    let mut endpoint = IndexMap::new();
    let is_terminal = matches!(path.first(), Some(PathKey::None));
    if !is_terminal
        && let Some(owner_path) = owner_block_path(config, path)
        && let Some(OrderedValue::Map(block)) = lookup_path(config, &owner_path)
    {
        for key in ENDPOINT_KEYS {
            if let Some(val) = block.get(*key) {
                let val = if URL_KEYS.contains(key)
                    && let OrderedValue::Str(url) = val
                {
                    OrderedValue::Str(normalize_route_base_url(url))
                } else {
                    val.clone()
                };
                endpoint.insert((*key).to_owned(), val);
            }
        }
        if is_route_owner(&owner_path) {
            let (provider, url) = resolve_route_identity(block);
            endpoint.insert(
                "resolved".to_owned(),
                OrderedValue::Seq(vec![
                    OrderedValue::Str(provider),
                    OrderedValue::Str(normalize_route_base_url(&url)),
                ]),
            );
        }
    }
    let payload = OrderedValue::Seq(vec![
        OrderedValue::Seq(path.iter().map(PathKey::to_ordered).collect()),
        OrderedValue::Map(endpoint),
    ]);
    sha256_hex(payload.to_sorted_json().as_str())
}

fn owner_block_path(config: &OrderedValue, path: &[PathKey]) -> Option<Vec<PathKey>> {
    let head = match path.first()? {
        PathKey::Str(s) => s.as_str(),
        _ => return None,
    };
    if head == "model" {
        if matches!(path.get(1), Some(PathKey::Str(s)) if s == "aliases") && path.len() > 3 {
            return Some(path[..3].to_vec());
        }
        return Some(vec![PathKey::Str("model".to_owned())]);
    }
    if head == "model_aliases" && path.len() > 2 {
        return Some(path[..2].to_vec());
    }
    if matches!(head, "fallback_model" | "fallback_providers") {
        if matches!(
            lookup_path(config, &[PathKey::Str(head.to_owned())]),
            Some(OrderedValue::Seq(_))
        ) && matches!(path.get(1), Some(PathKey::Idx(_)))
        {
            return Some(path[..2].to_vec());
        }
        return Some(vec![PathKey::Str(head.to_owned())]);
    }
    if head == "auxiliary" && path.len() > 2 {
        if matches!(path.get(2), Some(PathKey::Str(s)) if s == "fallback_chain") && path.len() > 4 {
            return Some(path[..4].to_vec());
        }
        return Some(path[..2].to_vec());
    }
    if matches!(head, "providers" | "custom_providers") && path.len() >= 2 {
        return Some(path[..2].to_vec());
    }
    Some(path[..path.len().saturating_sub(1)].to_vec())
}

fn is_route_owner(owner: &[PathKey]) -> bool {
    matches!(
        owner.first(),
        Some(PathKey::Str(s))
            if matches!(
                s.as_str(),
                "model" | "model_aliases" | "fallback_model" | "fallback_providers" | "auxiliary"
            )
    )
}

fn lookup_path<'a>(root: &'a OrderedValue, path: &[PathKey]) -> Option<&'a OrderedValue> {
    let mut cur = root;
    for key in path {
        cur = match (cur, key) {
            (OrderedValue::Map(map), PathKey::Str(name)) => map.get(name)?,
            (OrderedValue::Seq(items), PathKey::Idx(idx)) => items.get(*idx)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn resolve_route_identity(block: &IndexMap<String, OrderedValue>) -> (String, String) {
    let provider = block
        .get("provider")
        .and_then(OrderedValue::as_str)
        .map_or("", str::trim);
    let base_url = block
        .get("base_url")
        .or_else(|| block.get("api_base"))
        .and_then(OrderedValue::as_str)
        .map_or("", str::trim);
    let resolved_provider = if !provider.is_empty() && !provider.eq_ignore_ascii_case("auto") {
        provider.to_ascii_lowercase()
    } else if !base_url.is_empty() {
        "custom".to_owned()
    } else {
        "auto".to_owned()
    };
    (resolved_provider, base_url.to_owned())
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
