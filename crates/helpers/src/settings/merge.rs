//! How the settings of the user, the defaults and the rules of the administrator become one. It is a part of
//! `hermes_cli.config`, and `hermes_cli.config_model_section`.

use serde_json::{Value, json};

use super::{Dictionary, backend, env_refs, errors, errors::section, managed};
use crate::{
    python::{is_true, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
    step::Step,
};

macro_rules! config {
    ($name:literal) => {
        concat!("hermes_cli.config:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        config!("_deep_merge"),
        |call, r#override: Value| async move {
            let base = Live::argument(call, "base");
            let rows: Value = base.field("").await?;
            let merged = json!(merged(
                &Dictionary::or_empty(Some(&rows)),
                Dictionary::or_empty(Some(&r#override))
            ));
            if base.is_one_of(&[errors::EMPTY]).await? {
                let empty: Value = base.field("_empty").await?;
                let class = base.other(errors::EMPTY);
                return Ok(json!(
                    class
                        .part_of_named("", [merged], json!({"empty": empty}))
                        .await?
                ));
            }
            Ok::<_, HermesError>(merged)
        }
    ),
    flow!(
        config!("_normalize_max_turns_config"),
        |call, config: Value| async move {
            let config = Dictionary::or_empty(Some(&config));
            turns(&Live::name(call, config!("logger")), config).await
        }
    )
    .alone(),
    flow!(
        config!("_canonicalize_config"),
        |call, config: Value| async move {
            let config = Dictionary::or_empty(Some(&config));
            canonical(&Live::name(call, config!("logger")), config).await
        }
    )
    .alone(),
    flow!(
        "hermes_cli.config_model_section:_normalize_root_model_keys",
        |call| async {
            let given = Live::argument(call, "config");
            let rows: Value = given.field("").await?;
            let config = Dictionary::or_empty(Some(&rows));
            if !has_model_work(&config) {
                return Ok(json!(given));
            }
            Ok::<_, HermesError>(json!(model_keys(&given, config).await?))
        }
    )
    .alone(),
    flow!(
        "hermes_cli.config_providers:_warn_once_per_provider",
        |call| async {
            let provider: String = Live::argument(call, "provider_key")
                .field::<Option<_>>("")
                .await?
                .unwrap_or_default();
            let signature: String = Live::argument(call, "signature").field("").await?;
            let args: Tuple<Vec<Value>> = Live::argument(call, "args").field("").await?;
            let text: String = Live::argument(call, "msg").field("").await?;
            warn_once(
                &Live::name(call, WARNED),
                (&provider, &signature),
                &text,
                args.items,
            )
            .await
        }
    ),
    plain!(
        "hermes_cli.config_providers:coerce_provider_id",
        &[],
        |call, value: Value| { provider_id(&value)? }
    ),
    flow!(
        "hermes_cli.moa_config:apply_user_moa_presets",
        |call, raw: Value| async move {
            let Some(presets) = presets_of(&raw) else {
                return Ok(());
            };
            let merged = Live::argument(call, "merged");
            match merged.make("get", ["moa"]).await? {
                Some(moa) if moa.is_one_of(&["builtins:dict"]).await? => {
                    moa.put("", "presets", presets).await
                }
                _ => Ok::<_, HermesError>(()),
            }
        }
    ),
    flow!(
        config!("_merge_managed_overlay"),
        |call, expanded: Value| async move {
            let near = Live::name(call, config!("logger"));
            let (config, rules) = with_rules(&near, Dictionary::or_empty(Some(&expanded))).await?;
            Ok::<_, HermesError>(Tuple {
                items: (config, rules.unwrap_or_default()),
            })
        }
    )
    .alone(),
    flow!("utils.files:fast_safe_load", |call| async {
        let stream = Live::argument(call, "stream");
        let text = if stream
            .is_one_of(&["builtins:str", "builtins:bytes"])
            .await?
        {
            stream.field::<Value>("").await?
        } else {
            stream.call("read", ()).await?
        };
        read_yaml(&stream, text).await
    }),
    flow!("hermes_yaml:safe_load", |call| async {
        let stream = Live::argument(call, "stream");
        let text = if stream
            .is_one_of(&["builtins:str", "builtins:bytes"])
            .await?
        {
            stream.field::<Value>("").await?
        } else {
            stream.call("read", ()).await?
        };
        read_yaml(&stream, text).await
    }),
    flow!(
        "utils.files:load_yaml_file_readonly",
        |call, path: crate::rules::values::AnyPath| async move {
            super::shared::read(&Live::name(call, config!("logger")), &path.0).await
        }
    )
    .alone(),
    plain!(
        config!("resolve_turn_limit"),
        &[],
        |call, raw: Value, default: i64| { turn_limit(&raw, default) }
    ),
    plain!(
        config!("cfg_get"),
        &[],
        |call, cfg: Value, keys: Tuple<Vec<Value>>, default: Value| {
            let mut node = cfg;
            for key in keys.items {
                match Dictionary::of(&node).and_then(|rows| rows.get(&key).cloned()) {
                    Some(value) => node = value,
                    None => return crate::rules::Answer::of(&default),
                }
            }
            node
        }
    ),
];

const WARNED: &str = "hermes_cli.config_providers:_PROVIDER_NORMALIZE_WARNED";

async fn read_yaml(near: &Live<'_>, text: Value) -> Step<Value> {
    let text = match &text {
        Value::String(text) => text.clone(),
        other => {
            let bytes: crate::rules::values::Bytes = serde_json::from_value(other.clone())
                .map_err(|_| {
                    HermesError::new(
                        "builtins:TypeError",
                        "a YAML document must be text or bytes",
                    )
                })?;
            backend::text_of(&bytes.0)?.to_owned()
        }
    };
    backend::value_of(near, &text).await
}

/// The rows of both. In both, a part of settings becomes one part. A part wins against `None`.
pub(super) fn merged(base: &Dictionary, over: Dictionary) -> Dictionary {
    let mut all = base.clone();
    for (key, value) in over.0 {
        let old = all.get(&key).and_then(Dictionary::of);
        match (old, Dictionary::of(&value)) {
            (Some(old), Some(new)) => all.set(key, json!(merged(&old, new))),
            (Some(_), None) if value.is_null() => {}
            _ => all.set(key, value),
        }
    }
    all
}

/// `max_turns` belongs to the part `agent`. Older files have it at the top.
async fn turns(near: &Live<'_>, mut config: Dictionary) -> Step<Dictionary> {
    let mut agent = section(near, &config, "agent").await?;
    if config.has("max_turns") && !agent.has("max_turns") {
        agent.put("max_turns", config.value("max_turns"));
    }
    if !agent.0.is_empty() || config.has("agent") {
        config.put("agent", json!(agent));
    }
    config.take("max_turns");
    Ok(config)
}

pub(super) async fn canonical(near: &Live<'_>, config: Dictionary) -> Step<Dictionary> {
    let config = turns(near, config).await?;
    models(near, config).await
}

/// The settings of the model in their one form.
pub(super) async fn models(near: &Live<'_>, config: Dictionary) -> Step<Dictionary> {
    if has_model_work(&config) {
        model_keys(near, config).await
    } else {
        Ok(config)
    }
}

fn has_model_work(config: &Dictionary) -> bool {
    let model = config.value("model");
    let is_work = Dictionary::of(&model).is_some_and(|model| {
        let provider = model.value("provider");
        !provider.is_null() && !provider.is_string()
            || ["api_base", "model", "name"]
                .iter()
                .any(|key| model.some(key).is_some())
            || ["default", "model", "name"].iter().any(|key| {
                model
                    .named(key)
                    .is_some_and(ferrmes_access::access::dictionary::is_dictionary)
            })
    });
    is_work
        || ["provider", "base_url", "context_length", "api_base"]
            .iter()
            .any(|key| config.some(key).is_some())
}

fn first_true<'v>(values: [Option<&'v Value>; 2]) -> Option<&'v Value> {
    values.into_iter().flatten().next()
}

fn stripped(value: Option<&Value>) -> String {
    value.map_or_else(String::new, |value| strip(&str_of(value)).to_owned())
}

async fn model_keys(near: &Live<'_>, mut config: Dictionary) -> Step<Dictionary> {
    let given = config.value("model");
    let mut model = Dictionary::of(&given).unwrap_or_default();
    if model.0.is_empty()
        && !ferrmes_access::access::dictionary::is_dictionary(&given)
        && is_true(&given)
    {
        model.put("default", given);
    }
    if !config.has("model") {
        config.put("model", Value::Null);
    }
    for key in ["default", "model", "name"] {
        let Some(inner) = model.named(key).and_then(Dictionary::of) else {
            continue;
        };
        let name = stripped(first_true([inner.some("model"), inner.some("default")]));
        let provider = stripped(inner.some("provider"));
        model.put(key, name);
        if !provider.is_empty() && ["", "auto"].contains(&stripped(model.some("provider")).as_str())
        {
            model.put("provider", provider);
        }
        for (extra, _) in &inner.0 {
            let extra = str_of(extra);
            if ["model", "default", "provider"].contains(&extra.as_str()) {
                continue;
            }
            let text = "config.yaml: unsupported model.%s.%s is discarded when normalizing the model ID; move it to model.%s if intended";
            let args = vec![json!(key), json!(extra), json!(extra)];
            warn_once(
                near,
                ("model-section", &format!("discarded:{key}.{extra}")),
                text,
                args,
            )
            .await?;
        }
    }
    for key in ["provider", "base_url", "context_length"] {
        let root = config.take(key);
        if is_true(&root) && model.some(key).is_none() {
            model.put(key, root);
        }
    }
    let provider = model.value("provider");
    if !provider.is_null() {
        model.put("provider", strip(&str_of(&provider)));
    }
    for old in [config.take("api_base"), model.take("api_base")] {
        if is_true(&old) && model.some("base_url").is_none() {
            model.put("base_url", old);
        }
    }
    let alias = first_true([model.some("model"), model.some("name")]).cloned();
    if let Some(alias) = alias.filter(|_| model.some("default").is_none()) {
        model.put("default", alias);
    }
    if model.some("default").is_some() {
        model.take("model");
        model.take("name");
    }
    config.put("model", json!(model));
    Ok(config)
}

fn provider_id(value: &Value) -> Option<String> {
    if value.is_null() {
        return Some(String::new());
    }
    crate::python::known_repr(value).map(|_| strip(&str_of(value)).to_owned())
}

async fn warn_once(
    near: &Live<'_>,
    (provider, signature): (&str, &str),
    text: &str,
    args: Vec<Value>,
) -> Step<()> {
    let warned = near.other(WARNED);
    let key = Tuple {
        items: (if provider.is_empty() { "?" } else { provider }, signature),
    };
    if warned.call::<bool>("__contains__", [&key]).await? {
        return Ok(());
    }
    warned.call::<Value>("add", [&key]).await?;
    let args: Vec<Value> = std::iter::once(text.into()).chain(args).collect();
    near.other("hermes_cli.config_providers:logger")
        .call("warning", args)
        .await
}

fn presets_of(raw: &Value) -> Option<Value> {
    let moa = Dictionary::of(raw)?.named("moa").and_then(Dictionary::of)?;
    moa.named("presets")
        .filter(|it| ferrmes_access::access::dictionary::is_dictionary(it))
        .cloned()
}

/// The presets of the user replace those that Hermes comes with. They are no addition.
pub(super) fn put_presets(config: &mut Dictionary, raw: &Dictionary) {
    let Some(presets) = presets_of(&json!(raw)) else {
        return;
    };
    if let Some(mut moa) = config.named("moa").and_then(Dictionary::of) {
        moa.put("presets", presets);
        config.put("moa", json!(moa));
    }
}

/// The settings with the rules of the administrator over them, and these rules.
pub(super) async fn with_rules(
    near: &Live<'_>,
    config: Dictionary,
) -> Step<(Dictionary, Option<Value>)> {
    let rules = managed::config(near, false).await?;
    if rules.0.is_empty() {
        return Ok((config, None));
    }
    let known = json!(rules);
    let (config, rules) = managed::same_models(config, models(near, rules).await?);
    let rules = env_refs::expand(near, json!(rules)).await?;
    Ok((
        merged(&config, Dictionary::or_empty(Some(&rules))),
        Some(known),
    ))
}

/// How many turns the agent can have. A number below 1 is no limit.
fn turn_limit(raw: &Value, default: i64) -> i64 {
    let unlimited = i64::MAX;
    let number = match raw {
        Value::Number(number) => number
            .as_i64()
            .map(i128::from)
            .or_else(|| Some(number.as_f64()?.trunc() as i128)),
        Value::String(text) => {
            let word = strip(text).to_lowercase();
            if word.is_empty() {
                None
            } else if UNLIMITED.contains(&word.as_str()) {
                return unlimited;
            } else {
                let whole = crate::python::integer(&word).map(i128::from);
                whole.or_else(|| {
                    word.parse::<f64>()
                        .ok()
                        .filter(|it| it.is_finite())
                        .map(|it| it.trunc() as i128)
                })
            }
        }
        _ => None,
    };
    match number {
        None => {
            if !raw.is_null() && !raw.is_boolean() {
                tracing::debug!(
                    "resolve_turn_limit: unparseable value {} → default {default}",
                    repr(raw)
                );
            }
            default
        }
        Some(number) if number <= 0 => unlimited,
        Some(number) => i64::try_from(number).unwrap_or(unlimited),
    }
}

const UNLIMITED: [&str; 9] = [
    "none",
    "null",
    "unlimited",
    "infinite",
    "infinity",
    "inf",
    "∞",
    "-1",
    "0",
];
