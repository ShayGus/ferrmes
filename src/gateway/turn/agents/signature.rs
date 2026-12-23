//! What an agent was built with. When one of these things changes, the chat gets a new agent.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::super::tools::{or_nothing, quiet};
use crate::gateway::{
    access::{
        ask::Done,
        dictionary::{Dictionary, rows},
    },
    busy::{NONE, made, partial},
    python::{json_dumps, sorted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Object, Truth, Tuple, members},
    },
};

const MEMORY: &str = "_MEMORY_IDENTITY_PROVIDER_MEMO";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_agent_cache:_first_agent", |call| async {
        match Live::optional(call, "entry") {
            Some(entry) => Ok(agent_of(&entry).await?.or(Some(entry))),
            None => Ok(None),
        }
    })
    .keeps(&["entry"]),
    turn!("gateway.run_agent_cache:_tuple_agent", |call| async {
        match Live::optional(call, "entry") {
            Some(entry) => agent_of(&entry).await,
            None => Ok(None),
        }
    })
    .keeps(&["entry"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._extract_cache_busting_config",
        |call, user_config: Value| async {
            let class = Live::argument(call, "cls");
            settings_of(&class, &Dictionary::or_empty(Some(&user_config))).await
        }
    )
    .keeps(&["cls"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._memory_provider_identity_signature",
        |call, provider_name: Value| async {
            let name = provider_name.as_str().map(strip);
            let Some(name) = name.filter(|name| !name.is_empty()) else {
                return Ok(json!({}));
            };
            let class = Live::argument(call, "cls");
            let sign = quiet(sign_of_memory(&class, name).await)?;
            Ok(sign.flatten().unwrap_or_else(|| json!({})))
        }
    )
    .keeps(&["cls"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._agent_config_signature",
        |call,
         model: Value,
         runtime: Value,
         enabled_toolsets: Value,
         ephemeral_prompt: Value,
         cache_keys: Value,
         user_id: Value,
         user_id_alt: Value,
         skip_context_files: Truth| async {
            let _ = call;
            let login = Dictionary::or_empty(Some(&runtime));
            let key = login.value("api_key");
            // Two keys can start with the same letters, so the whole key counts.
            let key = Some(or_nothing(&key)).filter(|key| !key.is_empty());
            let part = |name: &str| login.named(name).cloned().unwrap_or_else(|| "".into());
            let mut tools = members(&enabled_toolsets).cloned().unwrap_or_default();
            tools.sort_by_cached_key(or_nothing);
            let prompt = or_nothing(&ephemeral_prompt);
            let all = json!([
                model,
                key.map_or_else(String::new, |key| hex(key.as_bytes())),
                part("base_url"),
                part("provider"),
                part("requested_provider"),
                part("api_mode"),
                in_order(&login.value("capabilities")),
                tools,
                prompt,
                in_order(&cache_keys),
                or_nothing(&user_id),
                or_nothing(&user_id_alt),
                skip_context_files.0,
            ]);
            let text = json_dumps(&sorted(all))
                .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
            Ok(hex(text.as_bytes()).chars().take(16).collect::<String>())
        }
    ),
];

/// The agent in an entry `(agent, sign, ...)`.
pub(super) async fn agent_of<'a>(entry: &Live<'a>) -> Done<Option<Live<'a>>> {
    if entry.is_one_of(&["builtins:tuple"]).await? && entry.is_true().await? {
        return entry.item(0).await;
    }
    Ok(None)
}

pub(super) fn hex(bytes: &[u8]) -> String {
    lower::encode_string(&Sha256::digest(bytes))
}

/// `sorted(dictionary.items())`.
fn in_order(dictionary: &Value) -> Vec<(String, Value)> {
    let all = rows(dictionary).into_iter();
    let mut all: Vec<_> = all
        .map(|(key, value)| (key.to_owned(), value.clone()))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// The value of a setting, or `None` when the file does not have it.
fn setting(all: &Dictionary, section: &str, key: &str) -> Option<Value> {
    Dictionary::of(all.named(section)?)?.named(key).cloned()
}

async fn settings_of(class: &Live<'_>, file: &Dictionary) -> Done<Dictionary> {
    let names = "_CACHE_BUSTING_CONFIG_KEYS";
    let Items(names): Items<Tuple<(String, String)>> = class.field(names).await?;
    let names: Vec<_> = names.into_iter().map(|name| name.items).collect();
    let (sections, keys): (Vec<_>, Vec<_>) = names.iter().cloned().unzip();
    let usual = "gateway.run_agent_cache:DEFAULT_CONFIG";
    let get = Object::name("gateway.run_agent_cache:cfg_get");
    let get = partial(class, (get, Object::name(usual)), json!({})).await?;
    let usual = made("builtins:map", &(get, sections, keys));
    let usual: Vec<Value> = class.function("builtins:list", [usual]).await?;
    let mut all = Dictionary::default();
    for ((section, key), usual) in names.iter().zip(usual) {
        let value = match file.named(section) {
            // An old way to write this setting.
            Some(is_on @ Value::Bool(_)) if section == "checkpoints" => {
                (key == "enabled").then(|| is_on.clone())
            }
            _ => setting(file, section, key),
        };
        all.put(&format!("{section}.{key}"), value.unwrap_or(usual));
    }
    let tools = class.other("tools.registry:registry");
    let count = quiet(tools.known_field::<Value>("_generation").await)?;
    all.put(
        "tools.registry_generation",
        count.flatten().unwrap_or_default(),
    );
    let memory = setting(file, "memory", "provider");
    let sign = "_memory_provider_identity_signature";
    let sign: Value = class.call(sign, [memory]).await?;
    for (key, value) in rows(&sign) {
        all.put(&format!("memory.{key}"), value.clone());
    }
    Ok(all)
}

/// The loaded provider stays in the memory, because this happens for each message.
async fn sign_of_memory(class: &Live<'_>, name: &str) -> Done<Option<Value>> {
    let known = class.part(MEMORY).await?;
    let provider = if let Some(provider) = known.make("get", [name]).await? {
        provider
    } else {
        let load = async {
            let load = class.other("plugins.memory:load_memory_provider");
            load.make_named("", [name], json!({"register_skills": false}))
                .await
        };
        // Another thread can hang while it loads a plugin.
        let wait = class.other("plugins.plugin_loader:bounded_load_wait");
        let Some(provider) = wait.within("", NONE, load).await? else {
            return Ok(None);
        };
        known.put("", name, &provider).await?;
        provider
    };
    let sign: Value = provider.call("identity_signature", ()).await?;
    Ok(Dictionary::of(&sign).map(|_| sign))
}
