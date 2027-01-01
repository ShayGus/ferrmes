//! Offline comparisons with the unmodified output of the pinned Hermes
//! adapter. Regenerate with test-kit/webhook_oracle.py.

mod random;
mod wire;

use super::{WebhookSettings, delivery, filters::Filters, prompt::Prompt, silence};
use crate::testing::{Log, read_json};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn cases(key: &str) -> Vec<(Value, Value)> {
    let read = |file| {
        let mut value: Value = read_json(file);
        let Value::Array(rows) = value[key].take() else {
            panic!("missing {key}")
        };
        rows
    };
    let inputs = read("webhook_cases.json");
    let answers = read("webhook_answers.json");
    assert_eq!(inputs.len(), answers.len());
    inputs.into_iter().zip(answers).collect()
}

fn settings(case: &Value) -> Result<Value, String> {
    let settings = WebhookSettings::read(
        |name| case["env"][name].as_str().map(str::to_owned),
        std::path::PathBuf::default(),
        case["enabled"].as_bool(),
        &case["extra"],
    )?;
    for (name, route) in &settings.routes {
        settings.validate(name, route)?;
    }
    Ok(
        json!({"host":(!settings.host.is_empty()).then_some(&settings.host),"port":settings.port,
        "enabled":settings.enabled,"token":settings.token(),"limit":settings.rate_limit,
        "size":settings.max_body_bytes,"timeout":settings.script_timeout.as_secs()}),
    )
}

#[test]
fn profile_settings_and_startup() {
    for (case, answer) in cases("settings") {
        assert_eq!(
            settings(&case).unwrap_or_else(|e| json!({"error":e})),
            answer,
            "{case}"
        );
    }
}

fn lines(home: &Path) -> Vec<String> {
    Log::lines()
        .into_iter()
        .filter(|s| s.contains(" gateway.platforms.webhook"))
        .map(|s| s.replace(home.to_str().unwrap(), "HOME"))
        .collect()
}

async fn transform(case: &Value, home: &Path) -> Value {
    Log::start();
    let payload = &case["payload"];
    let event = case["event"].as_str().unwrap_or("push");
    let event_value = json!(event);
    let filters = Filters {
        root: home,
        variables: &std::env::vars().collect(),
        payload,
        event: &event_value,
        headers: &case["headers"],
    };
    let matched = match filters.matches(&case["filters"]).await {
        Ok(matched) => matched,
        Err(raised) => return json!({"raised":raised,"log":lines(home)}),
    };
    let render = Prompt {
        payload,
        event: &event_value,
        name: case["route"].as_str().unwrap_or("route"),
    };
    let template = case["template"].as_str().unwrap_or_default();
    let prompt = if case["mcp"] == true {
        render.message(&json!({"prompt":template,"mcp_event":{}}))
    } else {
        render.render(template)
    }
    .unwrap();
    let mut result = json!({"matched":matched,"prompt":prompt,"log":lines(home)});
    if let Some(key) = case["coalesce"].as_str() {
        result["key"] = json!(render.group_key(key).unwrap());
    }
    if let Some(extra) = case.get("extra") {
        result["extra"] = render.extra(extra);
    }
    result
}

#[tokio::test]
async fn filters_templates_and_groups() {
    let home = tempfile::tempdir().unwrap();
    let inputs: Value = read_json("webhook_cases.json");
    for (name, data) in inputs["files"].as_object().unwrap() {
        fs::write(home.path().join(name), data.as_str().unwrap()).unwrap();
    }
    for (case, answer) in cases("transform") {
        assert_eq!(transform(&case, home.path()).await, answer, "{case}");
    }
}

#[test]
fn scoped_chat_keys() {
    for (case, answer) in cases("identity") {
        let chat = delivery::chat_key(
            case[0].as_str(),
            case[1].as_str().unwrap(),
            case[2].as_str().unwrap(),
        );
        assert_eq!(json!([chat, delivery::route_from_chat(&chat)]), answer);
    }
    assert_eq!(
        delivery::route_from_chat("webhook:legacy:msg").as_deref(),
        Some("legacy")
    );
    assert_eq!(delivery::route_from_chat("webhook:v2:invalid"), None);
}

#[test]
fn retained_fields() {
    let runtime = wire::Fixture::new(&Value::Null);
    for (case, answer) in cases("destination") {
        let saved = delivery::validate(&runtime, &case).unwrap_or_else(|e| json!({"error":e}));
        assert_eq!(saved, answer, "{case}");
    }
}

#[test]
fn silence_markers() {
    for (case, answer) in cases("silence") {
        assert_eq!(silence::silent(case.as_str().unwrap()), answer, "{case}");
    }
}

/// ferrmes-r6p allows the existing conversions for values that cannot be
/// expressed in the channel's JSON type. Keep both original forms intact.
#[test]
fn named_json_replacements() {
    let cases: Value = read_json("webhook_cases.json");
    let answers: Value = read_json("webhook_answers.json");
    let named = [
        ("leading_half", r#""\ud81a""#, json!("\u{fffd}")),
        ("trailing_half", r#""\udc99""#, json!("\u{fffd}")),
        ("pair", r#""\ud83c\udf32""#, json!("🌲")),
        ("nan", "NaN", json!("nan")),
        ("inf", "Infinity", json!("inf")),
        ("negative_inf", "-Infinity", json!("-inf")),
        ("overflow", "Infinity", json!("inf")),
        ("negative_overflow", "-Infinity", json!("-inf")),
        (
            "large",
            "18446744073709551616",
            json!("18446744073709551616"),
        ),
        (
            "negative",
            "-9223372036854775809",
            json!("-9223372036854775809"),
        ),
        ("limit", "18446744073709551615", json!(u64::MAX)),
    ];
    assert_eq!(cases["unusual"].as_object().unwrap().len(), named.len());
    assert_eq!(answers["unusual"].as_object().unwrap().len(), named.len());
    for (name, literal, expected) in named {
        let capture = &answers["unusual"][name];
        let bytes = base16ct::lower::decode_vec(capture["body_hex"].as_str().unwrap()).unwrap();
        assert_eq!(bytes, cases["unusual"][name].as_str().unwrap().as_bytes());
        assert_eq!(capture["json_text"], format!("{{\"x\": {literal}}}"));
        assert_eq!(
            super::http::parse_body(&bytes),
            Ok(json!({"x":expected})),
            "{name}"
        );
    }
}

#[test]
fn hermes_json_encodings_and_python_numeric_equality() {
    let mut utf16 = vec![0xff, 0xfe];
    utf16.extend(r#"{"id":7}"#.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(super::http::parse_body(&utf16), Ok(json!({"id":7})));
    assert_eq!(
        super::http::parse_body(&[0, 0, 0xfe, 0xff, 0, 0, 0, 91, 0, 0, 0, 93]),
        Ok(json!([]))
    );
    assert_eq!(
        super::http::parse_body(&[0xff, 0xfe, 123, 0]),
        Err(super::http::BodyError::Unparseable)
    );
    assert_eq!(
        super::http::parse_body(&[0xff]),
        Err(super::http::BodyError::Decode)
    );
    let float = json!(9_223_372_036_854_775_808.0);
    assert!(super::value::equal(
        &json!(9_223_372_036_854_775_808_u64),
        &float
    ));
    assert!(!super::value::equal(
        &float,
        &json!(9_223_372_036_854_775_809_u64)
    ));
}
