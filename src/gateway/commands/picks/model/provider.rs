//! The provider of the model that a person picked: its settings, which the chat then keeps, and its secrets.

use serde_json::{Value, json};

use super::{
    super::super::{
        discard::storage,
        loose::{Pairs, clean, dict, text, to_text},
        step::{Step, new, refusal},
    },
    Params,
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_mutation_model:_provider_resolution_config",
        |call| {
            let authority = Live::argument(&call, "authority");
            let is_alone = is_true(&call.get("bypass").unwrap_or_default());
            with_current(&authority, call.get("config")?, is_alone).await
        }
    ),
    Rule::plain(
        "gateway.session_mutation_model:_custom_provider_name",
        &[],
        |call| Some(name_of(&call.get("entry")?).into()),
    ),
    Rule::plain(
        "gateway.session_mutation_model:_selected_provider_key_env",
        &[],
        |call| Some(env_name(&call.get("config")?, &call.get("provider")?).into()),
    ),
    function!(
        "gateway.session_mutation_model:_freeze_selected_provider",
        |call| {
            let target = Live::argument(&call, "frozen");
            let mut frozen: Params = call.get("frozen")?;
            let config: Value = call.get("config")?;
            let provider: Value = call.get("provider")?;
            let freeze = async {
                let done = freeze(&target, &config, &mut frozen, &provider).await?;
                target.call::<Value>("update", [frozen]).await?;
                Step::Ok(done.to_value())
            };
            freeze.await
        }
    ),
    Rule::plain(
        "gateway.session_mutation_model:_provider_key_slug",
        &[],
        |call| Some(slug_of(&call.get("key")?).into()),
    ),
    function!("gateway.session_mutation_model:_alias_credential", |call| {
        let authority = Live::argument(&call, "authority");
        alias_key(&authority, &Live::argument(&call, "result")).await
    }),
];

/// Where a value is in the configuration, such as `("providers", "acme", "api_key")`.
pub(super) type Path = Tuple<Vec<Value>>;

fn path(items: impl IntoIterator<Item = Value>) -> Path {
    let items = items.into_iter().collect();
    Tuple { items }
}

/// Sets a value as in a dictionary of Python: an older one keeps its place.
pub(super) fn put(all: &mut Vec<(Path, Value)>, path: Path, value: Value) {
    match all.iter_mut().find(|(known, _)| *known == path) {
        Some((_, old)) => *old = value,
        None => all.push((path, value)),
    }
}

/// The pairs of a dictionary. A number can be a name in the configuration, and then the keys are not all texts.
pub(in crate::gateway::commands::picks) fn pairs(value: &Value) -> Option<Vec<(Value, Value)>> {
    if let Some(all) = value.get("$map").and_then(Value::as_array) {
        let pair = |pair: &Value| Some((pair.get(0)?.clone(), pair.get(1)?.clone()));
        return all.iter().map(pair).collect();
    }
    let all = dict(value)?.iter();
    Some(
        all.map(|(key, value)| (key.clone().into(), value.clone()))
            .collect(),
    )
}

/// The dictionary with these pairs.
fn from_pairs(pairs: Vec<(Value, Value)>) -> Value {
    if pairs.iter().any(|(key, _)| !key.is_string()) {
        return json!({"$map": pairs});
    }
    let pairs = pairs.into_iter().map(|(key, value)| (text(&key), value));
    pairs.collect::<Params>().into()
}

/// What the choice of a provider changes besides the settings.
#[derive(Default)]
pub(super) struct Frozen {
    /// The secrets of the provider that the chat keeps from now on.
    pub(super) secrets: Vec<(Path, Value)>,
    /// The places in the configuration that lose their old secrets.
    gone: Vec<Path>,
    /// Another provider that has a new place, with the old one first.
    moved: Vec<(Path, Path)>,
}

impl Frozen {
    fn to_value(&self) -> Value {
        let map = |all: Vec<Value>| {
            if all.is_empty() {
                json!({})
            } else {
                json!({"$map": all})
            }
        };
        let secrets = self
            .secrets
            .iter()
            .map(|(path, value)| json!([path, value]));
        let moved = self.moved.iter().map(|(old, new)| json!([old, new]));
        let items = (
            map(secrets.collect()),
            new("builtins:set", [&self.gone], json!({})),
            map(moved.collect()),
        );
        json!(Tuple { items })
    }

    /// The new place of a secret.
    pub(super) fn moved(&self, old: Path) -> Path {
        let place = old.items.iter().take(2);
        let new = self
            .moved
            .iter()
            .find(|(from, _)| place.clone().eq(&from.items));
        match new {
            Some((_, to)) => path(to.items.iter().chain(old.items.iter().skip(2)).cloned()),
            None => old,
        }
    }

    pub(super) fn is_gone(&self, path: &Path) -> bool {
        let place = path.items.iter().take(2);
        self.gone.iter().any(|gone| place.clone().eq(&gone.items))
    }
}

/// The name of a provider without the differences that a person makes: `My Provider` is `custom:my-provider`. An entry
/// with a key in the configuration has the name of this key.
fn slug(name: &str, key: &str) -> String {
    let key = strip(key);
    let name = if key.is_empty() { strip(name) } else { key };
    let name = name.to_lowercase().replace(' ', "-");
    if name.starts_with("custom:") {
        name
    } else {
        format!("custom:{name}")
    }
}

fn slug_of(key: &Value) -> String {
    slug("", &to_text(key))
}

fn name_of(entry: &Value) -> String {
    slug(&word(entry, "name"), &word(entry, "provider_key"))
}

/// `str(entry.get(name) or '')` of Python.
fn word(entry: &Value, name: &str) -> String {
    let value = entry.get(name).filter(|value| is_true(value));
    value.map_or_else(String::new, text)
}

/// The variable with the key of the provider. The key itself stays out of the settings.
pub(super) fn env_name(config: &Value, provider: &Value) -> Value {
    let all = config.get("providers").and_then(pairs).unwrap_or_default();
    let entry = all.into_iter().find(|(key, _)| key == provider);
    let Some((_, entry)) = entry else {
        return Value::Null;
    };
    let name = ["key_env", "api_key_env"].map(|name| word(&entry, name));
    let name = name.iter().find(|name| !name.is_empty());
    let name = name.map(|name| strip(name)).filter(|name| !name.is_empty());
    name.map_or(Value::Null, Value::from)
}

/// The configuration of the chat with the providers that the profile has now. A provider that only the chat has stays.
async fn with_current(authority: &Live<'_>, config: Value, is_alone: bool) -> Step<Value> {
    if is_alone {
        return Ok(config);
    }
    let store = storage(authority).await?;
    let home = store.part("scope.profile_dir").await?;
    let load = "gateway.session_local:load_profile_config";
    let now: Value = authority.function(load, [home]).await?;
    if !now.is_object() {
        return Ok(config);
    }
    let mut config = config;
    let list = |config: &Value, name: &str| config.get(name).and_then(Value::as_array).cloned();
    let of_chat = config.get("providers").and_then(pairs);
    let of_profile = now.get("providers").and_then(pairs);
    if of_chat.is_some() || of_profile.is_some() {
        let of_profile = of_profile.unwrap_or_default();
        let mut known = Vec::new();
        for (key, _) in &of_profile {
            known.push(slug_of(key));
        }
        let mut all: Vec<(Value, Value)> = Vec::new();
        for (key, entry) in of_chat.unwrap_or_default() {
            if !known.contains(&slug_of(&key)) {
                all.push((key, entry));
            }
        }
        all.extend(of_profile);
        config["providers"] = from_pairs(all);
    }
    let of_chat = list(&config, "custom_providers");
    let of_profile = list(&now, "custom_providers");
    if of_chat.is_some() || of_profile.is_some() {
        // The gateway finds a secret again by the place of its provider in the list of the profile.
        let mut all = of_profile.unwrap_or_default();
        let count = all.len();
        let mut known = Vec::new();
        for entry in all.iter().filter(|entry| entry.is_object()) {
            known.push(name_of(entry));
        }
        for entry in of_chat.unwrap_or_default() {
            if !entry.is_object() || !known.contains(&name_of(&entry)) {
                all.push(entry);
            }
        }
        config["custom_providers"] = all.into();
        config["_profile_custom_count"] = count.into();
    }
    Ok(config)
}

/// Copies the settings of the picked provider into the settings of the chat, and nothing else. A later change in the
/// profile does not change the chat.
pub(super) async fn freeze(
    any: &Live<'_>,
    config: &Value,
    frozen: &mut Params,
    provider: &Value,
) -> Step<Frozen> {
    let mut done = Frozen::default();
    let find = "hermes_cli.runtime_provider_custom:named_custom_provider_config_path";
    let place: Option<Tuple<(String, Value)>> = any.function(find, (provider, config)).await?;
    let Some(place) = place else {
        return Ok(done);
    };
    let (section, mut index) = place.items;
    let entries = config.get(&section).cloned().unwrap_or_default();
    let place = |index: &Value| path([section.clone().into(), index.clone()]);
    let at =
        |index: &Value| usize::try_from(index.as_u64().unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
    let entry = match &entries {
        Value::Array(entries) => entries.get(at(&index)).cloned(),
        entries => {
            let all = pairs(entries).unwrap_or_default().into_iter();
            all.into_iter()
                .find(|(key, _)| *key == index)
                .map(|(_, entry)| entry)
        }
    };
    let Some(entry) = entry.filter(Value::is_object) else {
        return Ok(done);
    };
    // Python takes the secrets out of the copy.
    let secrets = any.other("builtins:dict").part_of("", ()).await?;
    let extract = async |index: &Value| {
        let copy = any.other("copy:deepcopy").part_of("", [&entry]).await?;
        let extract = "gateway.session_policy:_extract_config_secrets";
        any.function::<Value>(extract, (&copy, &secrets, place(index)))
            .await?;
        copy.field::<Value>("").await
    };
    done.gone.push(place(&index));
    if section == "providers" {
        let wanted = slug_of(&index);
        let mut all = Vec::new();
        for (key, entry) in frozen.get(&section).and_then(pairs).unwrap_or_default() {
            if slug_of(&key) == wanted {
                done.gone.push(place(&key));
            } else {
                all.push((key, entry));
            }
        }
        all.push((index.clone(), extract(&index).await?));
        frozen.insert(section.clone(), from_pairs(all));
    } else {
        let old = frozen.get(&section).and_then(Value::as_array).cloned();
        let mut all = old.unwrap_or_default();
        let name = name_of(&entry);
        let mut same = Vec::new();
        for (at, entry) in all.iter().enumerate() {
            if entry.is_object() && name_of(entry) == name {
                same.push(at);
            }
        }
        let count = config.get("_profile_custom_count").and_then(Value::as_u64);
        let count = count.map_or_else(
            || entries.as_array().map_or(0, Vec::len),
            |count| at(&count.into()),
        );
        if at(&index) >= count
            && let Some(own) = same.first()
        {
            // Only the chat has this provider, so it stays at its place.
            index = (*own).into();
        }
        let own = at(&index);
        while all.len() <= own {
            all.push(json!({}));
        }
        let other = all[own].clone();
        if other.is_object() && is_true(&other) && name_of(&other) != name {
            done.moved.push((place(&index), place(&all.len().into())));
            all.push(other);
        }
        for at in same {
            all[at] = json!({});
            done.gone.push(place(&at.into()));
        }
        done.gone.push(place(&index));
        all[own] = extract(&index).await?;
        frozen.insert(section.clone(), all.into());
    }
    let secrets: Pairs<Path, Value> = secrets.field("").await?;
    done.secrets = secrets.into_vec();
    Ok(done)
}

/// The key in a short name for a model, such as `fast: {model: ..., api_key: ...}`: the variable with the key, or the
/// path in the configuration and the key. It comes from the file, because a restart reads the file again.
async fn alias_key(authority: &Live<'_>, pick: &Live<'_>) -> Step<Value> {
    let answer = |env: Value, path: Value, key: Value| {
        let items = (env, path, key);
        json!(Tuple { items })
    };
    let none = || answer(Value::Null, Value::Null, Value::Null);
    let is_good = is_true(&pick.field("success").await?);
    let name: Value = if is_good {
        pick.field("resolved_via_alias").await?
    } else {
        "".into()
    };
    if !is_true(&name) {
        return Ok(none());
    }
    let store = storage(authority).await?;
    let file = store
        .part_of("scope.profile_dir.joinpath", ["config.yaml"])
        .await?;
    let raw = "hermes_cli.config:read_user_config_raw";
    let raw: Value = authority.function(raw, [&file]).await?;
    for section in [&["model_aliases"][..], &["model", "aliases"]] {
        let entries = section.iter().try_fold(&raw, |value, name| value.get(name));
        for (written, entry) in entries.and_then(pairs).unwrap_or_default() {
            let is_wanted = clean(&written).to_lowercase() == text(&name);
            if !is_wanted || !entry.get("model").is_some_and(is_true) {
                continue;
            }
            let key = word(&entry, "api_key");
            let key = strip(&key);
            if let Some(inner) = key.strip_prefix("${").and_then(|key| key.strip_suffix('}')) {
                let env = "hermes_cli.config:_env_ref_var_name";
                let env: Value = authority.function(env, [inner]).await?;
                if is_true(&env) {
                    return Ok(answer(env, Value::Null, Value::Null));
                }
            }
            if key.is_empty() {
                let env = word(&entry, "key_env");
                let env = Some(strip(&env)).filter(|env| !env.is_empty());
                return Ok(answer(json!(env), Value::Null, Value::Null));
            }
            let load = "gateway.run:_load_gateway_config";
            let mut value: Value = authority.function(load, [&file]).await?;
            let mut place: Vec<Value> = section.iter().map(|name| json!(name)).collect();
            place.extend([written, "api_key".into()]);
            for part in &place {
                let all = pairs(&value).unwrap_or_default().into_iter();
                let next = all.into_iter().find(|(key, _)| key == part);
                value = next.map_or(Value::Null, |(_, value)| value);
            }
            if !is_true(&value) {
                return Err(refusal("model_resolution_failed"));
            }
            return Ok(answer(Value::Null, json!(path(place)), value));
        }
    }
    Ok(none())
}
