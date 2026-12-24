//! How much a model thinks before it answers, as the settings say it.

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{
    python::{is_true, pattern, str_of, strip},
    rules::{Rule, macros::plain},
};

macro_rules! home {
    ($name:literal) => {
        concat!("hermes_constants:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(
        home!("parse_reasoning_effort"),
        &[],
        |call, effort: Value| effort_of(&effort)
    ),
    plain!(
        home!("resolve_per_model_reasoning_effort"),
        &[],
        |call, model: Option<String>, overrides: Value| {
            for_model(&model.unwrap_or_default(), &overrides)
        }
    ),
    plain!(home!("resolve_reasoning_config"), &[], |call,
                                                    cfg: Value,
                                                    model: Option<
        String,
    >| in_settings(
        &cfg,
        &model.unwrap_or_default()
    )),
];

const EFFORTS: [&str; 8] = [
    "minimal",
    "low",
    "medium",
    "high",
    "xhigh",
    "max",
    "ultra",
    "persistent",
];

/// The setting in the form that a request has. `None` leaves it to the model.
fn effort_of(effort: &Value) -> Option<Value> {
    let level = match effort {
        Value::Null | Value::Bool(true) => return None,
        Value::Object(parts) => {
            if parts.get("enabled") == Some(&Value::Bool(false)) {
                return Some(json!({"enabled": false}));
            }
            let level = parts
                .get("effort")
                .filter(|level| is_true(level))
                .map(str_of)
                .unwrap_or_default();
            let level = strip(&level);
            return (!level.is_empty()).then(|| json!({"enabled": true, "effort": level}));
        }
        effort => strip(&str_of(effort)).to_lowercase(),
    };
    match level.as_str() {
        "none" | "false" | "disabled" => Some(json!({"enabled": false})),
        level if EFFORTS.contains(&level) => Some(json!({"enabled": true, "effort": level})),
        _ => None,
    }
}

/// The names that people write for one model: with a dot or a dash in its version, with or without its maker.
fn spellings(model: &str) -> Vec<String> {
    static DASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\d)-(\d)"));
    static DOT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\d)\.(\d)"));
    const MAKERS: [&str; 12] = [
        "anthropic",
        "openai",
        "google",
        "openrouter",
        "groq",
        "mistral",
        "xai",
        "cohere",
        "perplexity",
        "together",
        "fireworks",
        "deepseek",
    ];
    const SHOPS: [&str; 5] = ["openrouter", "opencode", "fireworks", "groq", "together"];
    let mut all = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |name: String| {
        if !name.is_empty() && seen.insert(name.clone()) {
            all.push(name);
        }
    };
    let mut add_forms = |name: &str| {
        let (dashed, dotted) = (name.replace('.', "-"), name.replace('-', "."));
        let dots = |name: &str| DASH.replace_all(name, "$1.$2").into_owned();
        let dashes = |name: &str| DOT.replace_all(name, "$1-$2").into_owned();
        for form in [
            name.to_owned(),
            dashed.clone(),
            dotted.clone(),
            dots(name),
            dashes(name),
            dots(&dashed),
            dashes(&dotted),
        ] {
            add(form);
        }
    };
    add_forms(model);
    let parts: Vec<_> = model.split('/').collect();
    if let [_, .., last] = parts[..] {
        add_forms(last);
    }
    if parts.len() >= 3 {
        add_forms(&parts[1..].join("/"));
    }
    for (makers, slashes) in [(&MAKERS[..], 0), (&SHOPS[..], 1)] {
        let known: Vec<_> = all
            .iter()
            .filter(|name| name.matches('/').count() == slashes)
            .cloned()
            .collect();
        for name in known {
            for maker in makers {
                let full = format!("{maker}/{name}");
                if !all.contains(&full) {
                    all.push(full);
                }
            }
        }
    }
    all
}

/// The effort that the settings name for this model alone.
fn for_model(model: &str, overrides: &Value) -> Option<Value> {
    let overrides = overrides
        .as_object()
        .filter(|all| !all.is_empty() && !model.is_empty())?;
    let names = spellings(model);
    if let Some(effort) = names
        .iter()
        .filter_map(|name| overrides.get(name))
        .find_map(effort_of)
    {
        return Some(effort);
    }
    overrides.iter().find_map(|(name, effort)| {
        let parts: Vec<_> = name.split('/').collect();
        let [_, .., last] = parts[..] else {
            return None;
        };
        let mut forms = spellings(last);
        if parts.len() >= 3 {
            forms.extend(spellings(&parts[1..].join("/")));
        }
        forms
            .iter()
            .any(|form| names.contains(form))
            .then(|| effort_of(effort))?
    })
}

/// What the settings say for a model: its own effort, or else the one of all models.
fn in_settings(settings: &Value, model: &str) -> Option<Value> {
    let none = Map::new();
    let settings = settings.as_object().unwrap_or(&none);
    let agent = settings
        .get("agent")
        .and_then(Value::as_object)
        .unwrap_or(&none);
    let model = if model.is_empty() {
        let chosen = match settings.get("model") {
            Some(Value::Object(parts)) => {
                let named = |name: &str| parts.get(name).filter(|value| is_true(value));
                named("default").or_else(|| named("model"))
            }
            chosen => chosen,
        };
        chosen.and_then(Value::as_str).map_or("", strip)
    } else {
        model
    };
    let own = agent
        .get("reasoning_overrides")
        .and_then(|all| for_model(model, all));
    if own.is_some() {
        return own;
    }
    let effort = agent.get("reasoning_effort").unwrap_or(&Value::Null);
    let known = effort_of(effort);
    let is_given = is_true(effort) && !strip(&str_of(effort)).is_empty();
    if known.is_none() && is_given {
        let effort = str_of(effort);
        tracing::warn!("Unknown reasoning_effort '{effort}', using default (medium)");
    }
    known
}
