//! The model, the provider and the options that a request asks for.

use serde_json::{Map, Value, json};

use crate::gateway::{
    python::{is_true, str_of, strip},
    rules::{
        Answer, Rule,
        values::{Object, Plain},
    },
};

/// What Python returns if a request does not choose a tier. Nothing is a tier too.
const NO_TIER: &str = "gateway.platforms.api_server:_REQUEST_OPTION_MISSING";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server:_coerce_request_bool",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            Some(as_bool(&value, call.get("default")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_clean_request_string",
        &[],
        |call| Some(text(call.get::<Value>("value").as_ref()).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:_request_relay_metadata",
        &[],
        |call| {
            let Plain(body) = call.get("body")?;
            Some(Plain(metadata(&body)).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_request_options:_request_reasoning_config",
        &[],
        |call| {
            let Plain(options) = call.get("model_options")?;
            Some(reasoning(&options).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_request_options:_request_service_tier",
        &[NO_TIER],
        |call| {
            let Plain(options) = call.get("model_options")?;
            let tier = tier(&options).map(|tier| Plain(tier).into());
            Some(tier.unwrap_or_else(|| Object::need(NO_TIER).into()))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_request_options:_request_agent_overrides",
        &[],
        |call| {
            let Plain(body) = call.get("body")?;
            let default: Option<String> = call.get("virtual_model")?;
            Answer::of(&Plain(
                wishes(&body, default.as_deref(), call.get("allow_bare_model")?).into(),
            ))
        },
    ),
];

/// What the client wants to keep with the turn.
pub(super) fn metadata(body: &Value) -> Value {
    let data = body.get("metadata").filter(|data| data.is_object());
    data.cloned().unwrap_or_else(|| json!({}))
}

/// A yes or no from a client. Some send `"false"` as a text.
pub(super) fn as_bool(value: &Value, default: bool) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::String(text) => match strip(text).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Value::Number(_) => is_true(value),
        _ => default,
    }
}

/// The text without the space around it. An empty one, and a value that is no text, is nothing.
pub(super) fn text(value: Option<&Value>) -> Option<&str> {
    let text = strip(value?.as_str()?);
    (!text.is_empty()).then_some(text)
}

/// How much the model thinks. An unknown value is ignored.
/// The speed that the request asks for. It can ask for nothing, which is another thing than no word about it.
pub(super) fn tier(options: &Value) -> Option<Value> {
    if let Some(tier) = options.get("service_tier") {
        return Some(match tier {
            Value::String(_) => text(Some(tier)).into(),
            other => other.clone(),
        });
    }
    let fast = options.get("fast")?;
    Some(as_bool(fast, false).then_some("priority").into())
}

pub(super) fn reasoning(options: &Value) -> Option<Value> {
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
    let options = options.as_object()?;
    let nested = |name| {
        options
            .get("reasoning")
            .and_then(|options| options.get(name))
    };
    let effort = options
        .get("reasoning_effort")
        .or_else(|| nested("effort"))
        .filter(|effort| !effort.is_null());
    let effort = effort.map_or_default(str_of);
    let effort = strip(&effort).to_lowercase();
    let is_enabled = nested("enabled").and_then(Value::as_bool);
    if is_enabled == Some(false) || effort == "none" {
        Some(json!({"enabled": false}))
    } else if EFFORTS.contains(&effort.as_str()) {
        Some(json!({"enabled": true, "effort": effort}))
    } else {
        (is_enabled == Some(true)).then(|| json!({"enabled": true}))
    }
}

/// What the request wants instead of the settings. Many programs send the name of some model of `OpenAI`, so a model
/// without a provider counts only with `is_model_enough`. `default` is the name for the model of the settings.
pub(super) fn wishes(
    body: &Value,
    default: Option<&str>,
    is_model_enough: bool,
) -> Map<String, Value> {
    let mut wishes = Map::new();
    let provider = text(body.get("provider"));
    if let Some(provider) = provider {
        wishes.insert("requested_provider".to_owned(), provider.into());
    }
    let model = text(body.get("model"))
        .filter(|model| Some(*model) != default && (provider.is_some() || is_model_enough));
    if let Some(model) = model {
        wishes.insert("requested_model".to_owned(), model.into());
    }
    if let Some(options @ Value::Object(_)) = body.get("model_options") {
        wishes.insert("model_options".to_owned(), options.clone());
    }
    wishes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effort_can_be_in_two_places() {
        let read = |options: Value| reasoning(&options).unwrap_or_default();
        let high = json!({"enabled": true, "effort": "high"});
        assert_eq!(read(json!({"reasoning_effort": " HIGH "})), high);
        assert_eq!(read(json!({"reasoning": {"effort": "high"}})), high);
        let off = json!({"enabled": false});
        assert_eq!(
            read(json!({"reasoning": {"enabled": false, "effort": "high"}})),
            off
        );
        assert_eq!(read(json!({"reasoning_effort": "a lot"})), Value::Null);
    }

    #[test]
    fn a_model_alone_is_no_wish_by_default() {
        let body = json!({"model": "gpt-4o"});
        assert!(wishes(&body, Some("hermes-agent"), false).is_empty());
        assert_eq!(wishes(&body, Some("gpt-4o"), true), Map::new());
        assert_eq!(wishes(&body, None, true)["requested_model"], "gpt-4o");
    }
}
