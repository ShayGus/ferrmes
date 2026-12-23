//! The settings about files that may go to a chat: only files of known folders, more folders of the user, and new files.
//!
//! The user writes them in `config.yaml`. The start of the gateway copies them to the environment. A profile that shares
//! the gateway reads its own `config.yaml` each time.

use serde_json::{Map, Value};

use super::Result;
use crate::gateway::{
    delivery::{caught, objects::shown},
    python::{is_true, strip},
    rules::{
        Call, Rule,
        live::Live,
        values::{members, to_text},
    },
};

const OWN_HOME: &str = "hermes_constants:get_hermes_home_override()";
const STRICT: &str = "$env:HERMES_MEDIA_DELIVERY_STRICT";
const FOLDERS: &str = "$env:HERMES_MEDIA_ALLOW_DIRS";
const RECENT: &str = "$env:HERMES_MEDIA_TRUST_RECENT_FILES";
const RECENT_SECONDS: &str = "$env:HERMES_MEDIA_TRUST_RECENT_SECONDS";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.media_policy:_flag_value",
        &[],
        |_call, value: Value, default: bool| flag(&value, default)
    ),
    plain!(
        "gateway.media_policy:_config_flag",
        &[],
        |_call, cfg: Map<String, Value>, key: String| Flag::named(&key)?.of(&cfg)
    ),
    flow!(
        "gateway.media_policy:_routed_gateway_cfg",
        &[OWN_HOME],
        |call| async { own_settings(call).await }
    ),
    flow!(
        "gateway.media_policy:media_delivery_strict",
        &[OWN_HOME, STRICT],
        |call| async { Flag::Strict.now(call, STRICT).await }
    ),
    flow!(
        "gateway.media_policy:media_delivery_allow_dirs",
        &[OWN_HOME, FOLDERS],
        |call| async {
            Ok(match own_settings(call).await? {
                Some(own) => folders(own.get("media_delivery_allow_dirs").unwrap_or(&Value::Null)),
                None => call.need(FOLDERS).unwrap_or_default(),
            })
        }
    ),
    flow!(
        "gateway.media_policy:media_delivery_trust_recent",
        &[OWN_HOME, RECENT],
        |call| async { Flag::Recent.now(call, RECENT).await }
    ),
    flow!(
        "gateway.media_policy:media_delivery_trust_recent_seconds",
        &[OWN_HOME, RECENT_SECONDS],
        |call| async {
            Ok(match own_settings(call).await? {
                Some(own) => match own.get("trust_recent_files_seconds") {
                    None | Some(Value::Null) => String::new(),
                    Some(value) => shown(value),
                },
                None => call.need(RECENT_SECONDS).unwrap_or_default(),
            })
        }
    ),
    flow!(
        "gateway.media_policy:_load_gateway_cfg",
        &[],
        |call, config: Option<Map<String, Value>>| async { all_settings(call, config).await }
    ),
    flow!(
        "gateway.media_policy:_set_env_default",
        &[],
        |call, env: String, value: String| async { set(call, &env, value).await }
    ),
    plain!(
        "gateway.media_policy:_allow_dirs_str",
        &[],
        |_call, allow_dirs: Value| folders(&allow_dirs)
    ),
    flow!(
        "gateway.media_policy:apply_media_policy_env",
        &[OWN_HOME],
        |call, config: Option<Map<String, Value>>| async {
            if is_own_home(call) {
                return Ok(());
            }
            if caught(to_environment(call, config).await)?.is_err() {
                tracing::debug!("apply_media_policy_env failed");
            }
            Ok(())
        }
    ),
];

#[derive(Clone, Copy)]
enum Flag {
    /// Only files of known folders may go. It is off when nobody set it.
    Strict,
    /// New files may go too. It is on when nobody set it.
    Recent,
}

impl Flag {
    fn named(name: &str) -> Option<Self> {
        match name {
            "strict" => Some(Self::Strict),
            "trust_recent_files" => Some(Self::Recent),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Recent => "trust_recent_files",
        }
    }

    const fn default(self) -> bool {
        matches!(self, Self::Recent)
    }

    /// The value in the settings. With a word that nobody knows, fewer files may go.
    fn of(self, settings: &Map<String, Value>) -> bool {
        match settings.get(self.name()) {
            None | Some(Value::Null) => self.default(),
            Some(value) => flag(value, !self.default()),
        }
    }

    async fn now(self, call: &Call, name: &'static str) -> Result<bool> {
        if let Some(own) = own_settings(call).await? {
            return Ok(self.of(&own));
        }
        let value: Option<String> = call.need(name);
        Ok(flag(&value.into(), self.default()))
    }
}

/// The user can write the value as a text with quotes.
fn flag(value: &Value, default: bool) -> bool {
    match value {
        Value::Null => return default,
        Value::Bool(value) => return *value,
        _ => {}
    }
    let text = to_text(value).unwrap_or_default();
    let text = strip(strip(&text).trim_matches(['"', '\''])).to_lowercase();
    match text.as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" | "" => false,
        _ => default,
    }
}

fn is_own_home(call: &Call) -> bool {
    call.need::<Value>(OWN_HOME)
        .is_some_and(|home| is_true(&home))
}

/// The part `gateway` of the settings of a profile that shares this gateway. `None` for the profile of the gateway.
async fn own_settings(call: &Call) -> Result<Option<Map<String, Value>>> {
    if !is_own_home(call) {
        return Ok(None);
    }
    let read = async {
        let settings = Live::name(call, "hermes_cli.config:load_config_readonly");
        let settings = settings.part_of("", ()).await?;
        settings.call::<Value>("get", ["gateway"]).await
    };
    Ok(Some(match caught(read.await)? {
        Ok(Value::Object(own)) => own,
        _ => Map::new(),
    }))
}

async fn all_settings(
    call: &Call,
    given: Option<Map<String, Value>>,
) -> Result<Map<String, Value>> {
    let mut all = if let Some(given) = given {
        given
    } else {
        let settings = Live::name(call, "hermes_cli.config:load_config");
        match caught(settings.call("", ()).await)? {
            Ok(Value::Object(settings)) => settings,
            _ => return Ok(Map::new()),
        }
    };
    Ok(match all.remove("gateway") {
        Some(Value::Object(own)) => own,
        _ => Map::new(),
    })
}

/// Copies the settings to the environment. A value that is there already wins.
async fn to_environment(call: &Call, given: Option<Map<String, Value>>) -> Result<()> {
    let settings = all_settings(call, given).await?;
    let has = |name: &str| settings.get(name).is_some_and(|value| !value.is_null());
    for (flag, name) in [
        (Flag::Strict, "HERMES_MEDIA_DELIVERY_STRICT"),
        (Flag::Recent, "HERMES_MEDIA_TRUST_RECENT_FILES"),
    ] {
        if has(flag.name()) {
            let value = if flag.of(&settings) { "1" } else { "0" };
            set(call, name, value.to_owned()).await?;
        }
    }
    if let Some(allowed) = settings.get("media_delivery_allow_dirs") {
        set(call, "HERMES_MEDIA_ALLOW_DIRS", folders(allowed)).await?;
    }
    Ok(())
}

/// Sets a value of the environment that is not there or empty.
async fn set(call: &Call, name: &str, value: String) -> Result<()> {
    let environment = Live::name(call, "os:environ");
    if value.is_empty() || environment.says("get", [name]).await? {
        return Ok(());
    }
    environment.run("__setitem__", (name, value)).await
}

/// More folders with files that may go, as one text.
fn folders(value: &Value) -> String {
    if let Some(folders) = members(value) {
        let folders = folders.iter().filter(|folder| is_true(folder));
        return folders.filter_map(to_text).collect::<Vec<_>>().join(":");
    }
    value.as_str().unwrap_or_default().to_owned()
}
