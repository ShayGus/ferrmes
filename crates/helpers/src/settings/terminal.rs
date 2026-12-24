//! The settings of the terminal as variables for the programs in it. It is `hermes_cli.terminal_env`, with the check
//! of a program that got its settings from the one that started it (`agent.safe_worker_policy`).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::Dictionary;
use crate::{
    helpers::{
        homes::shown,
        paths::{expand_user, text},
    },
    python::{json_dumps, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Set,
    },
    step::{Step, new},
};

macro_rules! terminal {
    ($name:literal) => {
        concat!("hermes_cli.terminal_env:", $name)
    };
}

macro_rules! policy {
    ($name:literal) => {
        concat!("agent.safe_worker_policy:", $name)
    };
}

const WARNED: &str = terminal!("_WARNED_LEGACY_TERMINAL_KEYS");

pub(super) const RULES: &[Rule] = &[
    flow!(terminal!("_warn_legacy_terminal_key_once"), |call, key: String, message: String| async move {
        warn_once(&Live::name(call, WARNED), &key, &message).await
    }),
    plain!(terminal!("terminal_env_value"), &[], |call, value: Value| to_text(&value).ok()?),
    plain!(terminal!("terminal_config_value_is_bridgeable"), &[], |call, key: String, value: Value| {
        is_given(&key, &value)
    }),
    flow!(
        terminal!("normalize_terminal_mapping"),
        |call, mapping: Value, warn_legacy: bool| async move {
            let near = Live::name(call, WARNED);
            table(&near, &mapping, warn_legacy).await
        }
    )
    .alone(),
    flow!(terminal!("terminal_config_owned_env_vars"), |call, terminal_config: Value| async move {
        let table = table(&Live::name(call, WARNED), &terminal_config, false).await?;
        let items = table.iter().filter(|(key, value)| is_given(key, value));
        let items: Vec<_> = items.map(|(key, _)| variable(key)).collect();
        Ok::<_, HermesError>(Set { items, is_frozen: false })
    })
    .alone(),
    plain!(terminal!("terminal_config_env_var_for_key"), &[], |call, key: String| {
        key.strip_prefix("terminal.").filter(|key| KEYS.contains(key)).map(variable)
    }),
    plain!(terminal!("is_ssh_remote_tilde_cwd"), &[], |call, backend: Option<String>, cwd: String| {
        is_far(&backend.unwrap_or_default(), &cwd)
    }),
    flow!(
        terminal!("format_terminal_env_value"),
        |call, cfg_key: String, value: Value, backend: String| async move {
            format(&Live::name(call, WARNED), &cfg_key, &value, &backend).await
        }
    )
    .alone(),
    flow!(
        terminal!("resolve_terminal_env"),
        |call, should_override: bool, warn_legacy: bool, raw_terminal: Value, default_terminal: Value, base_env: Option<Map<String, Value>>| async move {
            let near = Live::name(call, WARNED);
            let ask = Ask {
                raw: &raw_terminal,
                default: &default_terminal,
                wins: should_override,
                warn: warn_legacy,
            };
            resolve(&near, &ask, &base_env.unwrap_or_default()).await.map(|found| found.sent())
        }
    )
    .alone(),
    flow!(terminal!("apply_legacy_sudo_password"), |call, raw_terminal: Value| async move {
        let target = Live::argument(call, "target");
        let Some(value) = Dictionary::of(&raw_terminal).map(|rows| rows.value("sudo_password")) else {
            return Ok(());
        };
        if value.is_null() {
            return Ok(());
        }
        let password = str_of(&value);
        let near = Live::name(call, WARNED);
        if !password.is_empty() {
            let line = format!(
                "config.yaml: `terminal.sudo_password` is deprecated; move `SUDO_PASSWORD` to `{}/.env` (or remove it to use the interactive sudo prompt).",
                shown(&near, None).await?
            );
            warn_once(&near, "sudo_password", &line).await?;
        }
        if !target.call::<bool>("__contains__", ["SUDO_PASSWORD"]).await? {
            target.put("", "SUDO_PASSWORD", password).await?;
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(
        terminal!("apply_terminal_env"),
        |call, raw_terminal: Value, default_terminal: Value, should_override: bool| async move {
            let (near, target) = (Live::name(call, WARNED), Live::argument(call, "target"));
            let known: Value = near.function("builtins:dict", [&target]).await?;
            let known = known.as_object().cloned().unwrap_or_default();
            let ask = Ask { raw: &raw_terminal, default: &default_terminal, wins: should_override, warn: true };
            let found = resolve(&near, &ask, &known).await?;
            let pinned = if found.is_pinned { "1" } else { "0" };
            target.put("", "TERMINAL_DOCKER_IMAGE_PINNED", pinned).await?;
            for (name, value) in &found.values {
                if found.sources.get(name) != Some(&"env") {
                    target.put("", name, value).await?;
                }
            }
            Ok::<_, HermesError>(found.sent())
        }
    )
    .alone(),
    flow!(policy!("_current_policy"), |call| async {
        current_policy(&Live::name(call, policy!("_policy"))).await
    }),
    flow!(policy!("safe_worker_enabled"), |call| async {
        match current_policy(&Live::name(call, policy!("_policy"))).await? {
            Some(policy) => policy.field::<bool>("safe_mode").await,
            None => Ok(false),
        }
    })
    .alone(),
    flow!(policy!("worker_config_snapshot"), |call| async {
        match current_policy(&Live::name(call, policy!("_policy"))).await? {
            Some(policy) => {
                let text: String = policy.field("config_json").await?;
                policy.other("json:loads").make("", [text]).await
            }
            None => Ok(None),
        }
    })
    .alone(),
];

async fn current_policy<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(policy) = near.child("").await? else {
        return Ok(None);
    };
    if policy.field::<u32>("pid").await? != std::process::id() {
        let text = "worker policy cannot cross a fork; use a fresh exec";
        let own: u32 = near.function("os:getpid", ()).await?;
        if policy.field::<u32>("pid").await? != own {
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
    }
    Ok(Some(policy))
}

/// The settings of the terminal that a program in it can see.
const KEYS: [&str; 37] = [
    "backend",
    "modal_mode",
    "degraded_mode",
    "cwd",
    "temp_dir",
    "timeout",
    "lifetime_seconds",
    "docker_image",
    "docker_forward_env",
    "modal_image",
    "daytona_image",
    "vercel_runtime",
    "vercel_image",
    "ssh_host",
    "ssh_user",
    "ssh_port",
    "ssh_key",
    "ssh_sync_files",
    "ssh_passthrough_env",
    "container_cpu",
    "container_memory",
    "container_disk",
    "container_persistent",
    "docker_volumes",
    "docker_env",
    "docker_mount_cwd_to_workspace",
    "docker_network",
    "docker_extra_args",
    "docker_shm_size",
    "docker_run_as_host_user",
    "docker_snap_compat",
    "docker_persist_across_processes",
    "docker_shared_container_key",
    "docker_orphan_reaper",
    "sandbox_dir",
    "persistent_shell",
    "home_mode",
];

fn variable(key: &str) -> String {
    if key == "backend" {
        return "TERMINAL_ENV".to_owned();
    }
    format!("TERMINAL_{}", key.to_uppercase())
}

async fn warn_once(near: &Live<'_>, key: &str, line: &str) -> Step<()> {
    let warned = near.other(WARNED);
    if warned.call::<bool>("__contains__", [key]).await? {
        return Ok(());
    }
    warned.call::<Value>("add", [key]).await?;
    near.other(terminal!("logger"))
        .call("warning", [line])
        .await
}

fn to_text(value: &Value) -> Step<String> {
    if value.is_array() || Dictionary::of(value).is_some() {
        let value = crate::rules::values::dumped(value.clone())?;
        return json_dumps(&value)
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()));
    }
    Ok(str_of(value))
}

/// Whether the settings say something. A folder such as `auto` is a word for no folder.
fn is_given(key: &str, value: &Value) -> bool {
    !value.is_null() && !(key == "cwd" && [".", "auto", "cwd"].contains(&strip(&str_of(value))))
}

/// A folder that begins at the home of the user on another computer.
fn is_far(backend: &str, folder: &str) -> bool {
    strip(backend).to_lowercase() == "ssh" && (folder == "~" || folder.starts_with("~/"))
}

async fn table(near: &Live<'_>, given: &Value, warn: bool) -> Step<Map<String, Value>> {
    let Some(rows) = Dictionary::of(given) else {
        return Ok(Map::new());
    };
    let known = rows
        .0
        .iter()
        .filter_map(|(key, value)| Some((key.as_str()?.to_owned(), value.clone())));
    let mut table: Map<_, _> = known
        .filter(|(key, _)| KEYS.contains(&key.as_str()))
        .collect();
    if let Some(old) = rows.named("env_type") {
        if warn {
            let line =
                "config.yaml: `terminal.env_type` is deprecated; rename it to `terminal.backend`.";
            warn_once(near, "env_type", line).await?;
        }
        if !old.is_null() && !table.contains_key("backend") {
            table.insert("backend".to_owned(), old.clone());
        }
    }
    Ok(table)
}

async fn format(near: &Live<'_>, key: &str, value: &Value, backend: &str) -> Step<String> {
    match value {
        Value::String(folder) if key == "cwd" && !is_far(backend, strip(folder)) => {
            if !folder.starts_with('~') {
                return Ok(folder.clone());
            }
            let full = text(&expand_user(near, folder).await?);
            let is_open = folder.len() > 1 && folder.ends_with('/') && !full.ends_with('/');
            Ok(if is_open { full + "/" } else { full })
        }
        value => to_text(value),
    }
}

struct Ask<'a> {
    raw: &'a Value,
    default: &'a Value,
    /// Whether the settings of the user win against the variables.
    wins: bool,
    warn: bool,
}

/// The variables for the terminal. Each has its value and where it comes from.
struct Resolved {
    values: Map<String, Value>,
    sources: BTreeMap<String, &'static str>,
    backend: String,
    is_pinned: bool,
}

type Found<'v> = Option<(&'v Value, &'static str)>;

async fn resolve(near: &Live<'_>, ask: &Ask<'_>, env: &Map<String, Value>) -> Step<Resolved> {
    let raw = table(near, ask.raw, ask.warn).await?;
    let default = table(near, ask.default, false).await?;
    let find = |key: &str| -> Found<'_> {
        let mine = raw.get(key).filter(|value| is_given(key, value));
        let from_user = |source| mine.map(|value| (value, source));
        let from_env = || env.get(&variable(key)).map(|value| (value, "env"));
        let known = || {
            default
                .get(key)
                .filter(|value| is_given(key, value))
                .map(|value| (value, "default"))
        };
        from_user("config")
            .filter(|_| ask.wins)
            .or_else(from_env)
            .or_else(|| from_user("default"))
            .or_else(known)
    };
    let backend = find("backend").map_or_else(String::new, |(value, _)| str_of(value));
    let mut found = Resolved {
        values: Map::new(),
        sources: BTreeMap::new(),
        backend,
        is_pinned: false,
    };
    for key in KEYS {
        let Some((value, source)) = find(key) else {
            continue;
        };
        let value = if source == "env" {
            str_of(value)
        } else {
            format(near, key, value, &found.backend).await?
        };
        found.values.insert(variable(key), value.into());
        found.sources.insert(variable(key), source);
    }
    found.is_pinned = if found.sources.get("TERMINAL_DOCKER_IMAGE") == Some(&"config") {
        true
    } else if let Some(pinned) = env.get("TERMINAL_DOCKER_IMAGE_PINNED") {
        pinned == "1"
    } else {
        env.contains_key("TERMINAL_DOCKER_IMAGE")
    };
    Ok(found)
}

impl Resolved {
    fn sent(self) -> Value {
        let named = json!({
            "values": self.values, "sources": self.sources, "backend": self.backend,
            "docker_image_pinned": self.is_pinned,
        });
        json!(new(terminal!("ResolvedTerminalEnv"), (), named))
    }
}
