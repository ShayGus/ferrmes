//! The settings of the relay: the address of the connector, the bots behind it, the name of this gateway, and what the
//! connector has to know about the mentions.

use serde_json::{Map, Value, json};

use super::here;
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except},
    python::{NoValue, class_name, first_letters, is_true, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{inner, plain},
        values::{Object, Set, Tuple},
    },
};

const DISABLED: &str = "gateway.relay:relay_explicitly_disabled.<locals>.explicitly_disabled";
const NOT_DISABLED: &str = "gateway.relay:relay_explicitly_disabled.<locals>.<lambda>";
/// The name of the look of a new Hermes. It says nothing about this gateway.
const PLAIN_NAME: &str = "Hermes Agent";

/// A setting that is an address: its variable and its name in the file of the settings.
macro_rules! address {
    ($name:literal, $variable:literal, $key:literal) => {
        here!($name, |own| async {
            own.function::<Option<String>>("gateway.relay:_env_or_cfg_url", ($variable, $key))
                .await
        })
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay:relay_provision_problem",
        &["gateway.relay:_last_provision_problem"],
        |call| call.need::<Option<String>>("gateway.relay:_last_provision_problem")?
    ),
    here!("_load_cfg", |own| async {
        let load = "gateway.run:_load_gateway_config";
        let settings = except(own.made_by(load, ()).await)?.ok().flatten();
        match settings {
            Some(settings) if settings.is_one_of(&["builtins:dict"]).await? => Ok(json!(settings)),
            _ => Ok(json!({})),
        }
    }),
    here!("_gateway_cfg", |own| async {
        let settings = own.other("gateway.relay:_load_cfg").part_of("", ()).await?;
        let block = settings.make("get", ["gateway"]).await?;
        match block {
            Some(block) if block.is_one_of(&["builtins:dict"]).await? => Ok(json!(block)),
            _ => Ok(json!({})),
        }
    }),
    here!(
        "_env_or_cfg",
        |own, env_var: String, cfg_key: String| async {
            let given = variable(own, &env_var).await?;
            if !given.is_empty() {
                return Ok(given);
            }
            let block: Value = own.function("gateway.relay:_gateway_cfg", ()).await?;
            Ok(strip(&text_of(block.get(&cfg_key))).to_owned())
        }
    ),
    here!(
        "_env_or_cfg_url",
        |own, env_var: String, cfg_key: String| async {
            let value = setting(own, &env_var, &cfg_key).await?;
            Ok(some(value.trim_end_matches('/')))
        }
    ),
    here!("relay_explicitly_disabled", |own| async {
        let home = own.other("hermes_constants:get_hermes_home");
        let home = home.part_of("", ()).await?;
        let read = home.callback(DISABLED, json!({"home": home}), &[]).await?;
        let fallback = home.callback(NOT_DISABLED, json!({}), &[]).await?;
        home.function::<Value>(
            "gateway.config_loader:with_yaml_fallback",
            (&home, read, fallback),
        )
        .await
    }),
    inner!(DISABLED, |call| async {
        is_off(&Live::argument(call, "home")).await
    }),
    inner!(NOT_DISABLED, |_call| async { Ok(false) }),
    here!("relay_url", |own| async {
        if is_disabled(own).await? {
            return Ok(None);
        }
        let read = "gateway.relay:_env_or_cfg_url";
        own.function::<Option<String>>(read, ("GATEWAY_RELAY_URL", "relay_url"))
            .await
    }),
    here!("relay_platform_identities", |own| async {
        let names = variable(own, "GATEWAY_RELAY_PLATFORMS").await?;
        let names = parts(&names);
        if names.is_empty() {
            return Ok(vec![Tuple {
                items: ("relay".to_owned(), String::new()),
            }]);
        }
        let known: Map<String, Value> =
            own.function("gateway.relay:_relay_bot_ids_map", ()).await?;
        let bot_of = |name: &str| {
            let number = known.get(name)?.get("botId")?;
            Some(strip(&str_of(number)).to_owned())
        };
        let identities = names.into_iter().map(|name| Tuple {
            items: (name.clone(), bot_of(&name).unwrap_or_default()),
        });
        Ok(identities.collect())
    }),
    here!("relay_fronted_platforms", |own| async {
        let mut names = Set {
            items: Vec::new(),
            is_frozen: false,
        };
        if is_disabled(own).await? {
            return Ok(names);
        }
        for (name, _) in identities(own).await? {
            if name != "relay" && !names.items.contains(&name) {
                names.items.push(name);
            }
        }
        Ok(names)
    }),
    here!("_relay_bot_ids_map", |own| async {
        let text = variable(own, "GATEWAY_RELAY_BOT_IDS").await?;
        if text.is_empty() {
            return Ok(json!({}));
        }
        let map = match parse(&text) {
            Ok(map) => map,
            Err(NoValue::OnlyPython) => own.function("json:loads", [text]).await?,
            Err(NoValue::Broken) => {
                tracing::warn!("GATEWAY_RELAY_BOT_IDS is not valid JSON; treating as empty");
                Value::Null
            }
        };
        Ok(if map.is_object() { map } else { json!({}) })
    }),
    here!("relay_platform_identity", |own| async {
        let first = identities(own).await?.into_iter().next();
        let items = first.unwrap_or_else(|| ("relay".to_owned(), String::new()));
        Ok(Tuple { items })
    }),
    here!("relay_connection_auth", |own| async {
        let name = setting(own, "GATEWAY_RELAY_ID", "relay_id").await?;
        let secret = setting(own, "GATEWAY_RELAY_SECRET", "relay_secret").await?;
        Ok(Tuple {
            items: (some(&name), some(&secret)),
        })
    }),
    address!("relay_endpoint", "GATEWAY_RELAY_ENDPOINT", "relay_endpoint"),
    here!("relay_route_keys", |own| async {
        let text = variable(own, "GATEWAY_RELAY_ROUTE_KEYS").await?;
        if !text.is_empty() {
            return Ok(parts(&text));
        }
        let block: Value = own.function("gateway.relay:_gateway_cfg", ()).await?;
        Ok(match block.get("relay_route_keys") {
            Some(keys) => list_of(keys),
            None => Vec::new(),
        })
    }),
    here!("relay_instance_id", |own| async {
        let name = setting(own, "GATEWAY_RELAY_INSTANCE_ID", "relay_instance_id");
        Ok(some(&name.await?))
    }),
    address!("relay_wake_url", "GATEWAY_RELAY_WAKE_URL", "relay_wake_url"),
    here!("relay_display_name", |own| async {
        let mut name = setting(own, "GATEWAY_RELAY_DISPLAY_NAME", "relay_display_name").await?;
        if name.is_empty() {
            let look = own.other("hermes_cli.skin_engine:get_active_skin");
            let read = async {
                let look = look.part_of("", ()).await?;
                look.call::<Value>("get_branding", ("agent_name", "")).await
            };
            let read = except(read.await)?.unwrap_or_default();
            strip(&text_of(Some(&read))).clone_into(&mut name);
            if name == PLAIN_NAME {
                name.clear();
            }
        }
        Ok(some(first_letters(&name, 64)))
    }),
    here!(
        "relay_relevance_policy",
        |own, platform: Option<String>| async {
            let platform = if let Some(platform) = platform {
                platform
            } else {
                let read = "gateway.relay:relay_platform_identity";
                let first: Tuple<(String, String)> = own.function(read, ()).await?;
                first.items.0
            };
            if platform.is_empty() || platform == "relay" {
                return Ok(Value::Null);
            }
            policy(own, &platform).await
        }
    ),
];

/// `value or None`.
pub(super) fn some(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

/// The words between the commas, without the empty ones.
fn parts(text: &str) -> Vec<String> {
    let parts = text.split(',').map(strip).filter(|part| !part.is_empty());
    parts.map(str::to_owned).collect()
}

/// A setting that is a list, or a text with commas.
fn list_of(value: &Value) -> Vec<String> {
    let list = value
        .as_array()
        .or_else(|| value.get("$tuple").and_then(Value::as_array));
    match list {
        Some(list) => {
            let list = list.iter().map(|part| strip(&str_of(part)).to_owned());
            list.filter(|part| !part.is_empty()).collect()
        }
        None => parts(&text_of(Some(value))),
    }
}

/// `os.environ.get(name, "").strip()`.
pub(super) async fn variable(own: &Live<'_>, name: &str) -> Step<String> {
    let value: String = own.function("os:environ.get", (name, "")).await?;
    Ok(strip(&value).to_owned())
}

/// A setting from the variable, else from the file of the settings.
async fn setting(own: &Live<'_>, variable: &str, key: &str) -> Step<String> {
    own.function("gateway.relay:_env_or_cfg", (variable, key))
        .await
}

async fn is_disabled(own: &Live<'_>) -> Step<bool> {
    let ask = "gateway.relay:relay_explicitly_disabled";
    Ok(is_true(&own.function(ask, ()).await?))
}

/// The apps behind the relay, each with the number of its bot.
pub(super) async fn identities(own: &Live<'_>) -> Step<Vec<(String, String)>> {
    let read = "gateway.relay:relay_platform_identities";
    let all: Vec<Tuple<(String, String)>> = own.function(read, ()).await?;
    Ok(all.into_iter().map(|one| one.items).collect())
}

/// Whether the file of the settings turns the relay off.
async fn is_off(home: &Live<'_>) -> Step<bool> {
    let loader = |name: &str| home.other(&format!("gateway.config_loader:{name}"));
    let settings = loader("read_yaml_layers").part_of("", [home]).await?;
    if !settings.is_one_of(&["builtins:dict"]).await? {
        return Ok(false);
    }
    let block = settings.make("get", ["gateway"]).await?;
    let block = match block {
        Some(block) if block.is_one_of(&["builtins:dict"]).await? => block,
        _ => home.other("builtins:dict").part_of("", ()).await?,
    };
    let merge = loader("merge_platform_sections");
    let apps = merge.part_of("", (&settings, &block, json!({}))).await?;
    let own = block.make("get", ["platforms"]).await?;
    let only = [Object::name("gateway.config:Platform.RELAY")];
    let bridge = loader("bridge_platform_shared_keys");
    bridge
        .call::<Value>("", (&settings, own, json!({}), &apps, only))
        .await?;
    let Some(relay) = apps.make("get", ["relay"]).await? else {
        return Ok(false);
    };
    let known: Value = relay.field("").await?;
    let Some(known) = known.as_object() else {
        return Ok(false);
    };
    // An `extra` that is no block is a broken file, and the caller answers that.
    let is_given = match known.get("extra") {
        None => false,
        Some(Value::Object(extra)) => extra.get("_enabled_explicit").is_some_and(is_true),
        Some(other) => {
            let why = format!("'{}' object has no attribute 'get'", class_name(other));
            return Err(HermesError::new("builtins:AttributeError", why));
        }
    };
    if !is_given {
        return Ok(false);
    }
    let settings = home.other("gateway.config:PlatformConfig");
    let settings = settings.part_of("from_dict", [relay]).await?;
    Ok(!settings.part("enabled").await?.is_true().await?)
}

/// When the bot must answer in a group, for the connector. Nothing in the settings means that the connector decides.
/// The function `gateway.relay:relay_relevance_policy.<locals>._candidates` of Hermes is a part of it.
async fn policy(own: &Live<'_>, platform: &str) -> Step<Value> {
    let read = "gateway.relay:_load_cfg";
    let all: Value = except(own.function(read, ()).await)?.unwrap_or_default();
    let block =
        |of: &Value| -> Option<Map<String, Value>> { of.get(platform)?.as_object().cloned() };
    let under = |key: &str| all.get(key).unwrap_or(&Value::Null).clone();
    let known = block(&all)
        .or_else(|| block(under("gateway").get("platforms")?))
        .or_else(|| block(&under("platforms")))
        .unwrap_or_default();
    let must = match known.get("require_mention") {
        Some(must) => must.clone(),
        None => under("require_mention"),
    };
    let free = known.get("free_response_channels").cloned();
    let free = free
        .filter(|free| !free.is_null())
        .unwrap_or_else(|| under("free_response_channels"));
    let free = match &free {
        free @ (Value::String(_) | Value::Array(_)) => list_of(free),
        other if other.get("$tuple").is_some() => list_of(other),
        _ => Vec::new(),
    };
    let bots = format!("{}_ALLOW_BOTS", platform.to_uppercase());
    let bots = variable(own, &bots).await?.to_lowercase();
    let with_bots = ["mentions", "all"].contains(&bots.as_str());
    if must.is_null() && free.is_empty() && !with_bots {
        return Ok(Value::Null);
    }
    Ok(json!({
        "platform": platform, "requireAddress": is_true(&must), "freeResponseScopes": free,
        "allowOtherBots": with_bots,
    }))
}
