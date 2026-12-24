//! What the owner of the bot chose for Matrix. A variable of the profile wins over the settings file.

use serde::Serialize;
use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a},
    },
    python::{is_true, str_of, strip, whole_number},
    rules::{Rule, live::Live, values::Set},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.matrix.adapter:_normalize_e2ee_mode",
        &[],
        |call| Some(mode(&call.get("value")?).into()),
    ),
    function!(
        "plugins.platforms.matrix.adapter:_resolve_e2ee_mode",
        |call| {
            let extra: Option<Value> = call.get("extra")?;
            encryption(
                &Live::name(&call, "plugins.platforms.matrix.adapter:_get_scoped_secret"),
                extra.as_ref(),
            )
            .await
        }
    ),
    function!("plugins.platforms.matrix.adapter:_env_truthy", |call| {
        let (name, default): (String, String) = (call.get("name")?, call.get("default")?);
        let read = Live::name(&call, "plugins.platforms.matrix.adapter:_get_scoped_secret");
        is_on(&read, &name, &default).await
    }),
    function!("plugins.platforms.matrix.adapter:_env_number", |call| {
        let (name, default): (String, Value) = (call.get("name")?, call.get("default")?);
        let cast = Live::argument(&call, "cast");
        async {
            let raw = variable(&cast, &name, str_of(&default)).await?;
            match cast.call("", [raw]).await {
                Err(error) if is_a(&cast, &error, &["builtins:ValueError"]).await? => Ok(default),
                number => number,
            }
        }
        .await
    }),
    Rule::plain("plugins.platforms.matrix.adapter:_csv_set", &[], |call| {
        Some(json!(entries(&call.get("raw")?)).into())
    }),
    function!("plugins.platforms.matrix.adapter:_extra_csv_set", |call| {
        let (key, name): (String, String) = (call.get("key")?, call.get("env_name")?);
        let config = Live::argument(&call, "config");
        async {
            let read = config.other(&format!("{HERE}_extra_or_secret"));
            let raw = read
                .call_named(
                    "",
                    (config.given("config.extra"), key, name, ""),
                    json!({"blank_is_unset": false}),
                )
                .await?;
            Step::Ok(json!(entries(&raw)))
        }
        .await
    }),
    function!(
        "plugins.platforms.matrix.adapter:_resolve_max_message_length",
        |call| { most_bytes(&Live::argument(&call, "config")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._extra_truthy",
        |call| {
            let (key, name, default): (String, String, Value) = (
                call.get("key")?,
                call.get("env_name")?,
                call.get("default")?,
            );
            let value = setting(&Live::argument(&call, "config"), &key, &name, default).await;
            value.map(|value| match value {
                Value::Bool(value) => value,
                value => YES.contains(&str_of(&value).to_lowercase().as_str()),
            })
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._configured_bool",
        |call| {
            let config = Live::argument(&call, "config");
            async {
                let value: Value = config.call("extra.get", [config.given("key")]).await?;
                Step::Ok(match value {
                    Value::Null => None,
                    Value::Bool(_) | Value::String(_) => Some(!is_no(&value)),
                    value => Some(is_true(&value)),
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._parse_require_mention",
        |call| {
            let (key, name) = ("require_mention", "MATRIX_REQUIRE_MENTION");
            let value = setting(&Live::argument(&call, "config"), key, name, true.into()).await;
            value.map(|value| !is_no(&value))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._parse_thread_require_mention",
        |call| {
            let (key, name) = ("thread_require_mention", "MATRIX_THREAD_REQUIRE_MENTION");
            let value = setting(&Live::argument(&call, "config"), key, name, false.into()).await;
            value.map(|value| !is_no(&value))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_apply_yaml_config",
        |call| {
            let given = Live::argument(&call, "matrix_cfg");
            let names = given.other("plugins.platforms.matrix.adapter:_YAML_BRIDGE");
            given
                .function::<Value>(&format!("{HERE}_apply_yaml_bridge"), (&given, names))
                .await
        }
    ),
    function!("plugins.platforms.matrix.adapter:_extra_names", |call| {
        let extra: Option<Value> = call.get("config.extra")?;
        let read = Live::name(&call, "plugins.platforms.matrix.adapter:_get_scoped_secret");
        encryption(&read, extra.as_ref())
            .await
            .map(|mode| match mode {
                OFF => vec!["matrix"],
                _ => vec!["matrix", "matrix-e2ee"],
            })
    }),
    function!(
        "plugins.platforms.matrix.adapter:matrix_deps_present",
        |call| {
            let is_there = Live::name(&call, "pm:available")
                .call::<bool>("", ["matrix"])
                .await;
            except(is_there).map(Result::unwrap_or_default)
        }
    ),
    function!("plugins.platforms.matrix.gateway_env:_e2ee", |call| {
        let config = Live::argument(&call, "matrix_config");
        async {
            const FILE: &str = "plugins.platforms.matrix.gateway_env:";
            let read = async |name: &str| {
                config
                    .function::<String>(&format!("{FILE}getenv"), [name])
                    .await
            };
            let mode = strip(&read("MATRIX_E2EE_MODE").await?).to_lowercase();
            let is_named =
                ["required", "require", "optional", "prefer", "preferred"].contains(&mode.as_str());
            let is_on = is_named || {
                let raw = read("MATRIX_ENCRYPTION").await?;
                config
                    .function(&format!("{FILE}is_truthy_value"), [raw])
                    .await?
            };
            config.put("extra", "encryption", is_on).await?;
            if !mode.is_empty() {
                config.put("extra", "e2ee_mode", mode).await?;
            }
            let device = read("MATRIX_DEVICE_ID").await?;
            if !device.is_empty() {
                config.put("extra", "device_id", device).await?;
            }
            Step::Ok(Value::Null)
        }
        .await
    }),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._resolve_store_dir",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let folder = store(&me).await?;
                me.set("_store_dir", &folder).await?;
                Step::Ok(json!(folder))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._crypto_db_path",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let folder = match me.child("_store_dir").await? {
                    Some(folder) => folder,
                    None => store(&me).await?,
                };
                let file: Value = folder.call("__truediv__", ["crypto.db"]).await?;
                Step::Ok(file)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.get_diagnostics",
        |call| { state(&Live::argument(&call, "self")).await }
    ),
];

const YES: [&str; 3] = ["true", "1", "yes"];
const OFF: &str = "off";

/// Whether a text says no. Another text is a yes.
fn is_no(value: &Value) -> bool {
    match value {
        Value::Bool(value) => !value,
        value => ["false", "0", "no", "off"].contains(&str_of(value).to_lowercase().as_str()),
    }
}

/// A variable of the profile that the bot runs for.
pub(super) async fn variable(any: &Live<'_>, name: &str, default: impl Serialize) -> Step<Value> {
    any.function(&format!("{HERE}_get_scoped_secret"), (name, default))
        .await
}

/// Whether a variable of the profile says yes.
pub(super) async fn is_on(any: &Live<'_>, name: &str, default: &str) -> Step<bool> {
    let text = str_of(&variable(any, name, default).await?);
    Ok(YES.contains(&text.to_lowercase().as_str()))
}

async fn setting(config: &Live<'_>, key: &str, name: &str, default: Value) -> Step<Value> {
    let read = format!("{HERE}_extra_or_secret");
    let args = (config.given("config.extra"), key, name, default);
    config.function(&read, args).await
}

fn mode(value: &Value) -> &'static str {
    let text = if is_true(value) {
        strip(&str_of(value)).to_lowercase()
    } else {
        String::new()
    };
    match text.as_str() {
        "required" | "require" | "true" | "1" | "yes" | "on" => "required",
        "optional" | "prefer" | "preferred" => "optional",
        _ => OFF,
    }
}

/// What the owner wants for encrypted rooms.
async fn encryption(any: &Live<'_>, extra: Option<&Value>) -> Step<&'static str> {
    let own = |key: &str| extra.and_then(dict).and_then(|extra| extra.get(key));
    let explicit = match own("e2ee_mode").filter(|mode| is_true(mode)) {
        Some(mode) => mode.clone(),
        None => variable(any, "MATRIX_E2EE_MODE", "").await?,
    };
    if is_true(&explicit) {
        return Ok(mode(&explicit));
    }
    let old = is_on(any, "MATRIX_ENCRYPTION", "").await?;
    Ok(if own("encryption").map_or(old, is_true) {
        "required"
    } else {
        OFF
    })
}

/// The entries of a setting: a list, or a text with commas.
pub(super) fn entries(raw: &Value) -> Set<String> {
    let parts: Vec<String> = match raw {
        Value::Array(parts) => parts.iter().map(str_of).collect(),
        value => str_of(value).split(',').map(str::to_owned).collect(),
    };
    let mut items: Vec<String> = Vec::new();
    for part in &parts {
        let part = strip(part);
        if !part.is_empty() && !items.iter().any(|known| known == part) {
            items.push(part.to_owned());
        }
    }
    Set {
        items,
        is_frozen: false,
    }
}

/// The most bytes of one message. A server refuses an event that is too large.
async fn most_bytes(config: &Live<'_>) -> Step<i64> {
    const MOST: i64 = 15_000;
    let extra: Option<Value> = config.known_field("extra").await?;
    let args = (
        extra,
        "max_message_length",
        "MATRIX_MAX_MESSAGE_LENGTH",
        Value::Null,
    );
    let mut raw: Value = config
        .function(&format!("{HERE}_extra_or_secret"), args)
        .await?;
    if raw.is_null() || strip(&str_of(&raw)).is_empty() {
        let read = async {
            let table = config.other("gateway.platform_registry:platform_registry");
            match table.make("get", ["matrix"]).await? {
                Some(entry) => entry.field::<Value>("max_message_length").await,
                None => Ok(Value::Null),
            }
        };
        if let Ok(most) = except(read.await)?
            && is_true(&most)
        {
            raw = most;
        }
    }
    Ok(whole_number(&raw).map_or(MOST, |most| most.clamp(500, MOST)))
}

/// The folder for the keys of the encrypted rooms of this profile.
async fn store<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    me.other(&format!("{HERE}_get_hermes_dir"))
        .part_of("", ("platforms/matrix/store", "matrix/store"))
        .await
}

/// The state of the bot for a person who looks for a fault. A token or a password never leaves Python.
async fn state(me: &Live<'_>) -> Step<Value> {
    let is_set = async |path: &str| me.function::<bool>("builtins:bool", [me.given(path)]).await;
    let count = async |path: &str| me.given(path).length().await;
    let known = async |own: &str, of_the_client: &str| -> Step<Value> {
        let value: Value = me.field(own).await?;
        if is_true(&value) {
            return Ok(value);
        }
        let value = match me.child("_client").await? {
            Some(client) => client.known_field::<Value>(of_the_client).await?,
            None => None,
        };
        Ok(value.filter(is_true).unwrap_or_else(|| "".into()))
    };
    let hidden = |is_there: bool| if is_there { "***" } else { "" };
    let has_token = is_set("self._access_token").await?;
    let (user, device) = (
        known("_user_id", "mxid").await?,
        known("_device_id", "device_id").await?,
    );
    let last: Value = me.field("_last_sync_ts").await?;
    let now: f64 = me.function(&format!("{HERE}time.time"), ()).await?;
    let age = last
        .as_f64()
        .filter(|last| *last != 0.0)
        .map(|last| (now - last).max(0.0));
    let keys: Value = me.field("_crypto_db_path").await?;
    let keys: String = me.function("builtins:str", [keys]).await?;
    let has_recovery_key = {
        let key = me
            .other(&format!("{HERE}_scoped_recovery_key"))
            .part_of("", ())
            .await?;
        key.is_true().await?
    };
    Ok(json!({
        "platform": "matrix",
        "homeserver": me.given("self._homeserver"),
        "auth": {
            "access_token_present": has_token,
            "password_present": is_set("self._password").await?,
            "token_preview": hidden(has_token),
            "user_id": user,
            "device_id_present": is_true(&device),
            "device_id_preview": hidden(is_true(&device) && !strip(&str_of(&device)).is_empty()),
        },
        "sync": {
            "connected": me.child("_client").await?.is_some(),
            "joined_room_count": count("self._joined_rooms").await?,
            "last_sync_age_seconds": age,
        },
        "e2ee": {
            "mode": me.given("self._e2ee_mode"),
            "enabled": is_set("self._encryption").await?,
            "deps_available": me.function::<bool>(&format!("{HERE}_check_e2ee_deps"), ()).await?,
            "crypto_store_path": keys,
            "recovery_key_configured": has_recovery_key,
        },
        "policy": {
            "allowed_user_count": count("self._allowed_user_ids").await?,
            "allowed_room_count": count("self._allowed_room_ids").await?,
            "ignored_user_pattern_count": count("self._ignored_user_patterns").await?,
            "require_mention": me.given("self._require_mention"),
            "free_response_room_count": count("self._free_rooms").await?,
            "allow_room_mentions": me.given("self._allow_room_mentions"),
            "process_notices": me.given("self._process_notices"),
            "allow_public_rooms": is_on(me, "MATRIX_ALLOW_PUBLIC_ROOMS", "").await?,
        },
        "media": {"max_media_bytes": me.given("self._max_media_bytes")},
    }))
}

/// How many seconds of missed messages the bot reads after a start. 0 is none.
pub(super) fn window(value: &Value) -> i64 {
    whole_number(value).map_or_else(
        || {
            tracing::warn!("Matrix: invalid catch_up_window_seconds; using 0");
            0
        },
        |seconds| seconds.clamp(0, 86_400),
    )
}
