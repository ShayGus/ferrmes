//! Which model service the settings lead to. A key belongs to one address, so another address never gets it.

use serde_json::{Value, json};

use super::{Config, part, present, said};
use crate::gateway::{
    busy::Step,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Plain, Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_policy:profile_target",
        &[],
        |call, config: Plain| {
            Tuple {
                items: target(config.0.as_object()?),
            }
        }
    ),
    flow!(
        "gateway.session_policy:model_route",
        |call, block: Plain| async {
            let items = place(&Live::argument(call, "block"), block.0.as_object()).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_policy:bound_route_holds",
        |call, bound: Plain, bound_config: Plain, block: Plain, config: Plain| async {
            let near = Live::argument(call, "config");
            let (from, to) = ((&bound.0, &bound_config.0), (&block.0, &config.0));
            holds(&near, from, to).await
        }
    ),
    flow!(
        "gateway.session_policy:entry_serves",
        |call, block: Plain, config: Plain| async {
            serves(
                &Live::argument(call, "config"),
                block.0.as_object(),
                &config.0,
            )
            .await
        }
    ),
    flow!(
        "gateway.session_policy:_held_pick",
        |call, frozen: Plain, live: Plain| async {
            let near = Live::argument(call, "live");
            let empty = Config::new();
            let of = |value: &Plain| value.0.as_object().unwrap_or(&empty).clone();
            held_pick(&near, &of(&frozen), &of(&live))
                .await
                .map(|pick| Plain(Value::Object(pick)))
        }
    ),
    plain!(
        "gateway.session_policy:present_sections",
        &[],
        |call, config: Plain| {
            let Value::Object(config) = config.0 else {
                return None;
            };
            Plain(Value::Object(present(config)))
        }
    ),
];

/// What a pick of a model takes with it.
const PICKED: [&str; 8] = [
    "default",
    "provider",
    "base_url",
    "api_mode",
    "selection_profile",
    "api_key_from",
    "key_env",
    "api_key_env",
];

/// The model and the provider that a profile chooses. `auto` is no provider.
pub(super) fn target(config: &Config) -> (String, String) {
    match config.get("model") {
        Some(Value::Object(model)) => {
            let provider = said(model.get("provider"));
            let provider = if provider.to_lowercase() == "auto" {
                String::new()
            } else {
                provider
            };
            (said(model.get("default")), provider)
        }
        Some(Value::String(model)) => (strip(model).to_owned(), String::new()),
        _ => (String::new(), String::new()),
    }
}

/// An address in its shortest form, so that two ways to write it are equal.
pub(super) async fn address(near: &Live<'_>, value: Option<&Value>) -> Step<String> {
    if !value.is_some_and(is_true) {
        return Ok(String::new());
    }
    near.function(
        "hermes_cli.route_identity:normalize_route_base_url",
        [value],
    )
    .await
}

/// The provider and the address of a `model:` part. A key belongs to these two.
pub(super) async fn place(near: &Live<'_>, model: Option<&Config>) -> Step<(String, String)> {
    let Some(model) = model else {
        return Ok((String::new(), String::new()));
    };
    let provider = said(model.get("provider")).to_lowercase();
    Ok((provider, address(near, model.get("base_url")).await?))
}

/// The provider and the address, with the names that the settings give to a service.
pub(super) async fn resolved(
    near: &Live<'_>,
    model: &Value,
    config: &Value,
) -> Step<(String, String)> {
    let find = "gateway.session_route_identity:resolved_route";
    let known = json!([Plain(model.clone()), Plain(config.clone())]);
    Ok(near.function::<Tuple<_>>(find, known).await?.items)
}

/// Whether a model part still leads to the service that a key belongs to. Each side has its own settings.
pub(super) async fn holds(
    near: &Live<'_>,
    (bound, bound_config): (&Value, &Value),
    (block, config): (&Value, &Value),
) -> Step<bool> {
    let mut bound = bound.as_object().cloned().unwrap_or_default();
    let (name, url) = resolved(near, &json!(bound), bound_config).await?;
    if name == "auto" || resolved(near, block, config).await?.0 == "auto" {
        return Ok(place(near, Some(&bound)).await? == place(near, block.as_object()).await?);
    }
    if !url.is_empty() {
        bound.insert("base_url".to_owned(), json!(url));
    }
    let same = "gateway.session_route_identity:same_route";
    near.function(
        same,
        json!([
            Plain(json!(bound)),
            Plain(block.clone()),
            Plain(config.clone())
        ]),
    )
    .await
}

/// `False` when the model part names an address, and the entry with its key now has another one.
pub(super) async fn serves(near: &Live<'_>, model: Option<&Config>, config: &Value) -> Step<bool> {
    let Some(model) = model else { return Ok(true) };
    let url = address(near, model.get("base_url")).await?;
    if url.is_empty() {
        return Ok(true);
    }
    let mut entries = Vec::new();
    let provider = said(model.get("provider"));
    if !provider.is_empty() {
        let find = "gateway.session_route_identity:_named_entry";
        entries.push(
            near.function(find, json!([provider, Plain(config.clone())]))
                .await?,
        );
    }
    if let Some(Value::Array(path)) = model.get("api_key_from")
        && let [path @ .., _] = path.as_slice()
        && !path.is_empty()
    {
        let entry = path
            .iter()
            .try_fold(config, |entry, step| entry.get(step.as_str()?));
        entries.push(entry.cloned().unwrap_or_default());
    }
    for entry in entries {
        let known = entry.get("base_url").filter(|known| is_true(known));
        if known.is_some_and(|known| !strip(&str_of(known)).is_empty())
            && address(near, known).await? != url
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A picked model that still counts. At the address of the profile, all other parts come from the profile.
pub(super) async fn held_pick(near: &Live<'_>, frozen: &Config, live: &Config) -> Step<Config> {
    if place(near, Some(frozen)).await? != place(near, Some(live)).await? {
        return Ok(frozen.clone());
    }
    let rest = live
        .iter()
        .filter(|(key, _)| !PICKED.contains(&key.as_str()));
    let picked = PICKED.iter().filter_map(|key| frozen.get_key_value(*key));
    Ok(rest
        .chain(picked)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect())
}

/// The model part, or an empty one.
pub(super) fn model_of(config: &Config) -> Config {
    part(config, "model").cloned().unwrap_or_default()
}

/// The provider that the settings of a profile mean.
pub(super) async fn own_provider(near: &Live<'_>, config: &Config) -> Step<String> {
    let find = "gateway.session_route_identity:profile_route_identity";
    near.function(find, [Plain(json!(config))]).await
}

/// The name of a model for the settings, as the gateway finds it.
pub(super) async fn model_name(near: &Live<'_>, config: &Config) -> Step<Option<String>> {
    let find = "gateway.run:_resolve_gateway_model";
    let name: Option<String> = near.function(find, [Plain(json!(config))]).await?;
    Ok(name.filter(|name| !name.is_empty()))
}
