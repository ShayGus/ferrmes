//! The settings of the bot: from the variables, from the settings of the profile, and the private key from a file.
//!
//! A gateway can serve many profiles. The variables of the program belong to the first one, so in another profile only its
//! own settings count.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{fact, keys::owner_tag, own, task};
use crate::{
    apps::kit::{read_text, text_of},
    commands::step::{Step, except},
    python::{NoValue, is_true, json_dumps_compact, number, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{AnyPath, Dict, HermesPath, Object, Plain, Truth},
    },
};

pub const RULES: &[Rule] = &[
    task!(
        "_get_scoped_secret",
        |any, name: Value, default: Value| async {
            let named = json!({"external_fallback": true});
            own(any, "_shared_scoped_secret")
                .call_named::<Value>("", (name, default), named)
                .await
        }
    ),
    task!(
        "_scoped_platform_setting",
        |any, env_name: String, extra: Option<Dict>, key: String| async {
            setting(any, &env_name, &extra.unwrap_or_default().0, &key).await
        }
    ),
    fact!("_split_csv", |call, raw: Value| match raw {
        Value::String(text) => json!(text.split(',').collect::<Vec<_>>()),
        _ => json!(Object::argument("raw")),
    }),
    task!("_setting_or", |any,
                          env_name: String,
                          extra: Dict,
                          key: String,
                          default: Value| async {
        setting_or(any, &env_name, &extra.0, &key, default).await
    }),
    flow!(
        "plugins.platforms.buzz.adapter:_reply_to_mode",
        |call, extra: Dict| async { reply_mode(&Live::argument(call, "config"), &extra.0).await }
    ),
    task!("_configured_relay", |any, extra: Dict| async {
        server(any, &extra.0).await
    }),
    task!("_configured_home_channel", |any, extra: Dict| async {
        home_channel(any, &extra.0).await
    }),
    task!("_configured_cli_path", |any, extra: Dict| async {
        program(any, &extra.0).await
    }),
    task!(
        "_configured_credentials_file",
        |any, extra: Option<Dict>| async { key_file(any, &extra.unwrap_or_default().0).await }
    ),
    task!("_resolve_cli_path", |any, configured: String| async {
        find_program(any, configured).await
    }),
    task!(
        "_credentials_candidates",
        |any, extra: Option<Dict>| async {
            let files = key_files(any, &extra.unwrap_or_default().0).await?;
            Ok(files
                .into_iter()
                .map(|path| HermesPath { path })
                .collect::<Vec<_>>())
        }
    ),
    fact!("_credentials_key", |call, data: Plain| key_in(
        data.0.as_object()?
    )),
    task!(
        "_resolve_credentials_data",
        |any, extra: Option<Dict>| async {
            Ok(Plain(
                key_data(any, &extra.unwrap_or_default().0).await?.into(),
            ))
        }
    ),
    task!("_resolve_private_key", |any, extra: Option<Dict>| async {
        let key = secret(any, "BUZZ_PRIVATE_KEY").await?;
        if !key.is_empty() {
            return Ok(key);
        }
        Ok(key_in(&key_data(any, &extra.unwrap_or_default().0).await?))
    }),
    task!("_resolve_auth_tag", |any, extra: Option<Dict>| async {
        owner(any, &extra.unwrap_or_default().0).await
    }),
    task!("_profile_buzz_extra", |any| async {
        extra_of_profile(any).await
    }),
    task!("check_requirements", |any| async {
        if is_other_profile(any).await? {
            let extra = extra_of_profile(any).await?;
            let has_server = !server(any, &extra).await?.is_empty();
            return Ok(has_server && has_key(any, [extra]).await?);
        }
        Ok(!secret(any, "BUZZ_RELAY_URL").await?.is_empty() && has_key(any, ()).await?)
    }),
    flow!(
        "plugins.platforms.buzz.adapter:validate_config",
        |call| async { is_ready(&Live::argument(call, "config")).await }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:is_connected",
        |call| async { is_ready(&Live::argument(call, "config")).await }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:_apply_yaml_config",
        |call| async {
            let settings = Live::argument(call, "buzz_cfg");
            let extra = settings.make("get", ("extra", &settings)).await?;
            let nothing = settings.other("builtins:dict").part_of("", ()).await?;
            let extra = match extra {
                Some(extra) if extra.is_true().await? => extra,
                _ => nothing,
            };
            if !extra.is_one_of(&["builtins:dict"]).await? {
                return Ok(Value::Null);
            }
            let table = own(&settings, "_YAML_BRIDGE");
            own(&settings, "_apply_yaml_bridge")
                .call("", (extra, table))
                .await
        }
    ),
    task!("_env_enablement", |any| async { from_variables(any).await }),
];

pub(super) type Extra = Map<String, Value>;

/// The words for no.
pub(super) const NO: [&str; 4] = ["false", "0", "no", "off"];

async fn is_other_profile(any: &Live<'_>) -> Step<bool> {
    Ok(own(any, "_profile_scoped").call::<Truth>("", ()).await?.0)
}

/// `str(_get_scoped_secret(name, "") or "").strip()`.
async fn secret(any: &Live<'_>, name: &str) -> Step<String> {
    let value: Value = own(any, "_get_scoped_secret").call("", (name, "")).await?;
    Ok(strip(&text_of(Some(&value))).to_owned())
}

/// A setting that is no secret, or `None`.
pub(super) async fn setting(
    any: &Live<'_>,
    variable: &str,
    extra: &Extra,
    key: &str,
) -> Step<Value> {
    if !is_other_profile(any).await? {
        return own(any, "os.getenv").call("", [variable]).await;
    }
    let value: Value = own(any, "_get_scoped_secret").call("", [variable]).await?;
    Ok(if value.is_null() {
        extra.get(key).cloned().unwrap_or_default()
    } else {
        value
    })
}

pub(super) async fn setting_or(
    any: &Live<'_>,
    variable: &str,
    extra: &Extra,
    key: &str,
    normal: Value,
) -> Step<Value> {
    let value = setting(any, variable, extra, key).await?;
    Ok(if value.is_null() {
        extra.get(key).cloned().unwrap_or(normal)
    } else {
        value
    })
}

/// Whether answers go into the thread: `first` and `all` do that, and `off` does not.
pub(super) async fn reply_mode(config: &Live<'_>, extra: &Extra) -> Step<String> {
    let variable = "BUZZ_REPLY_TO_MODE";
    let mut mode: Value = if is_other_profile(config).await? {
        own(config, "_get_scoped_secret")
            .call("", [variable])
            .await?
    } else {
        own(config, "os.getenv").call("", [variable]).await?
    };
    if !is_true(&mode) {
        mode = config
            .known_field("reply_to_mode")
            .await?
            .unwrap_or_default();
    }
    let mode = if is_true(&mode) {
        str_of(&mode)
    } else {
        "first".to_owned()
    };
    let in_thread = setting_or(
        config,
        "BUZZ_REPLY_IN_THREAD",
        extra,
        "reply_in_thread",
        Value::Null,
    )
    .await?;
    let is_off =
        !in_thread.is_null() && NO.contains(&strip(&str_of(&in_thread)).to_lowercase().as_str());
    Ok(if is_off {
        "off".to_owned()
    } else {
        strip(&mode).to_lowercase()
    })
}

/// The address of the server of the community.
pub(super) async fn server(any: &Live<'_>, extra: &Extra) -> Step<String> {
    let mut value = setting(any, "BUZZ_RELAY_URL", extra, "relay_url").await?;
    if !is_true(&value) {
        value = extra.get("relay_url").cloned().unwrap_or_else(|| json!(""));
    }
    value
        .as_str()
        .map(|text| strip(text).to_owned())
        .ok_or_else(for_python)
}

/// The channel for messages that answer nobody, such as those of a timed job.
pub(super) async fn home_channel(any: &Live<'_>, extra: &Extra) -> Step<String> {
    let mut value = setting(any, "BUZZ_HOME_CHANNEL", extra, "home_channel").await?;
    if !is_true(&value) {
        value = json!(text_of(extra.get("home_channel")));
    }
    value
        .as_str()
        .map(|text| strip(text).to_owned())
        .ok_or_else(for_python)
}

/// The place of the program `buzz`, or an empty text.
pub(super) async fn program(any: &Live<'_>, extra: &Extra) -> Step<String> {
    let value = setting(any, "BUZZ_CLI_PATH", extra, "cli_path").await?;
    let value = strip(&text_of(Some(&value))).to_owned();
    find_program(
        any,
        if value.is_empty() {
            text_of(extra.get("cli_path"))
        } else {
            value
        },
    )
    .await
}

/// `Path(path).expanduser()`.
pub(super) async fn at_home(any: &Live<'_>, path: &Path) -> Step<PathBuf> {
    let path = any
        .other("pathlib:Path")
        .part_of(
            "",
            [HermesPath {
                path: path.to_owned(),
            }],
        )
        .await?;
    let HermesPath { path } = path.call("expanduser", ()).await?;
    Ok(path)
}

fn if_file(path: &Path) -> String {
    if path.is_file() {
        path.to_string_lossy().into_owned()
    } else {
        String::new()
    }
}

/// The program at the place in the settings, or in one of the usual places.
async fn find_program(any: &Live<'_>, place: String) -> Step<String> {
    if !place.is_empty() {
        return at_home(any, Path::new(&place))
            .await
            .map(|path| if_file(&path));
    }
    let found: Option<String> = own(any, "shutil.which").call("", ["buzz"]).await?;
    if let Some(found) = found.filter(|found| !found.is_empty()) {
        return Ok(found);
    }
    let HermesPath { path } = own(any, "Path.home").call("", ()).await?;
    Ok(if_file(&path.join("bin").join("buzz")))
}

/// The file with the private key that the settings name.
async fn key_file(any: &Live<'_>, extra: &Extra) -> Step<String> {
    let file = secret(any, "BUZZ_CREDENTIALS_FILE").await?;
    Ok(if file.is_empty() {
        strip(&text_of(extra.get("credentials_file"))).to_owned()
    } else {
        file
    })
}

/// The files that can have the private key. With many profiles, nobody knows whose file is in the usual folder.
async fn key_files(any: &Live<'_>, extra: &Extra) -> Step<Vec<PathBuf>> {
    let file = key_file(any, extra).await?;
    if !file.is_empty() {
        return Ok(vec![at_home(any, Path::new(&file)).await?]);
    }
    if own(any, "_is_multiplex_active")
        .call::<Truth>("", ())
        .await?
        .0
    {
        return Ok(Vec::new());
    }
    let AnyPath(folder) = own(any, "_DEFAULT_CREDENTIALS_DIR").field("").await?;
    let is_right = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.strip_suffix(".json")
            .is_some_and(|name| name.contains("credentials"))
    };
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = files.map(|file| file.path()).filter(is_right).collect();
    files.sort();
    Ok(files)
}

fn key_in(data: &Extra) -> String {
    let mut keys = ["nsec", "private_key_hex", "private_key"]
        .into_iter()
        .filter_map(|name| data.get(name)?.as_str());
    keys.find(|key| !strip(key).is_empty())
        .map_or_default(strip)
        .to_owned()
}

/// The content of the first file that has a private key.
async fn key_data(any: &Live<'_>, extra: &Extra) -> Step<Extra> {
    for file in key_files(any, extra).await? {
        let Ok(text) = read_text(&file) else {
            continue;
        };
        match parse(&text) {
            Ok(Value::Object(data)) if !key_in(&data).is_empty() => return Ok(data),
            Ok(_) | Err(NoValue::Broken) => {}
            Err(NoValue::OnlyPython) => return Err(for_python()),
        }
    }
    Ok(Map::new())
}

/// Whether there is a private key. `extra` are the arguments of the function.
async fn has_key(any: &Live<'_>, extra: impl serde::Serialize) -> Step<bool> {
    let key: Value = own(any, "_resolve_private_key").call("", extra).await?;
    Ok(is_true(&key))
}

/// The mark with which the owner says that the bot is theirs, or an empty text.
async fn owner(any: &Live<'_>, extra: &Extra) -> Step<String> {
    let mut tag = Value::from(secret(any, "BUZZ_AUTH_TAG").await?);
    if !is_true(&tag) {
        let has_own_key = !secret(any, "BUZZ_PRIVATE_KEY").await?.is_empty();
        if has_own_key && key_file(any, extra).await?.is_empty() {
            return Ok(String::new());
        }
        match key_data(any, extra).await?.remove("auth_tag") {
            Some(value) => tag = value,
            None => return Ok(String::new()),
        }
    }
    let tag = owner_tag(tag, "Buzz auth tag")?;
    json_dumps_compact(&tag)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

/// The settings of the bot in the file of this profile. It is empty when the first profile asks, and after a problem.
async fn extra_of_profile(any: &Live<'_>) -> Step<Extra> {
    if !is_other_profile(any).await? {
        return Ok(Map::new());
    }
    let read = async {
        // With a problem in one of these modules, there are no settings.
        let find = any
            .other("importlib:import_module")
            .part_of("", ["gateway.config_loader"])
            .await?;
        let find = find.part("platform_section").await?;
        let HermesPath { path } = any.function("hermes_constants:get_hermes_home", ()).await?;
        let file = HermesPath {
            path: path.join("config.yaml"),
        };
        let all = any
            .other("hermes_cli.config:read_user_config_raw")
            .make("", [file])
            .await?;
        Ok::<_, HermesError>((find, all))
    };
    let Ok((find, Some(all))) = except(read.await)? else {
        return Ok(Map::new());
    };
    if !all.is_one_of(&["builtins:dict"]).await? {
        return Ok(Map::new());
    }
    let gateway = all.make("get", ["gateway"]).await?;
    let apps: Value = match gateway {
        Some(gateway) if gateway.is_true().await? => gateway.call("get", ["platforms"]).await?,
        _ => Value::Null,
    };
    let section = find.part_of("", (all, "buzz", apps)).await?;
    let section: Value = section.value(0).await?;
    let extra = section.get("extra").unwrap_or(&section);
    Ok(extra.as_object().cloned().unwrap_or_default())
}

/// Whether the settings have a server and a private key.
async fn is_ready(config: &Live<'_>) -> Step<bool> {
    let extra: Option<Dict> = config.known_field::<Option<Dict>>("extra").await?.flatten();
    let Dict(extra) = extra.unwrap_or_default();
    let normal = || extra.get("relay_url").cloned().unwrap_or_else(|| json!(""));
    let server = if is_other_profile(config).await? {
        let server = setting(config, "BUZZ_RELAY_URL", &extra, "relay_url").await?;
        if server.is_null() { normal() } else { server }
    } else {
        let server: Value = own(config, "_get_scoped_secret")
            .call("", ("BUZZ_RELAY_URL", ""))
            .await?;
        if is_true(&server) { server } else { normal() }
    };
    Ok(is_true(&server) && has_key(config, [extra]).await?)
}

/// The settings of an owner who has only variables. `None` means that they are not there.
async fn from_variables(any: &Live<'_>) -> Step<Option<Extra>> {
    let server = secret(any, "BUZZ_RELAY_URL").await?;
    if server.is_empty() || !has_key(any, ()).await? {
        return Ok(None);
    }
    let mut extra = Map::new();
    extra.insert("relay_url".to_owned(), server.into());
    for (variable, key) in [
        ("BUZZ_CHANNELS", "channels"),
        ("BUZZ_POLL_INTERVAL", "poll_interval"),
        ("BUZZ_CLI_PATH", "cli_path"),
    ] {
        let value: Value = own(any, "_shared_scoped_secret")
            .call("", (variable, ""))
            .await?;
        let text = text_of(Some(&value));
        let text = strip(&text);
        let value = match key {
            _ if text.is_empty() => continue,
            "channels" => {
                let names = text.split(',').map(strip).filter(|name| !name.is_empty());
                Some(json!(names.collect::<Vec<_>>()))
            }
            "poll_interval" => number(&json!(text)).map(|number| match number {
                number if number.is_finite() => json!(number),
                number => json!({"$float": number.to_string()}),
            }),
            _ => Some(json!(text)),
        };
        if let Some(value) = value {
            extra.insert(key.to_owned(), value);
        }
    }
    let first = extra
        .get("channels")
        .and_then(|names| names.get(0))
        .cloned()
        .unwrap_or_else(|| json!(""));
    let named = json!({"home_env": "BUZZ_HOME_CHANNEL", "home_default": first});
    let home: Dict = own(any, "_seed_extra_from_env")
        .call_named("", [json!([])], named)
        .await?;
    extra.extend(home.0);
    Ok(Some(extra))
}

/// The settings of an adapter that Python made.
pub(super) async fn extra_of(config: &Live<'_>) -> Step<Extra> {
    let extra: Option<Option<Dict>> = config.known_field("extra").await?;
    Ok(extra.flatten().unwrap_or_default().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_key_with_a_text_counts() {
        let data = json!({"nsec": " ", "private_key_hex": 7, "private_key": " a "});
        assert_eq!(data.as_object().map(key_in).as_deref(), Some("a"));
    }
}
