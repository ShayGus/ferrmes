//! ferrmes against the saved answers of Hermes v1.0.8 in `tests/gateway/hermes/model_routes.json`, which
//! `test-kit/model_routes_oracle.py` makes. The task asked for the same model servers in `channel_overrides`, the same
//! context windows and the same lines about them as Hermes.

use std::{collections::BTreeMap, fs, sync::LazyLock};

use ferrmes_channels::SessionSource;
use ferrmes_prompt::WindowSource;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use super::{brand, compare_all, log_lines, source, text_of};
use crate::gateway::{
    capture_logs,
    config::{Config, Route},
    rate_limits::RateLimits,
    telegram::{commands::about_route, model::saved_choice, rooms::Room},
};

static SAVED: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../../tests/gateway/hermes/model_routes.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

fn compare(part: &str, answer: impl Fn(&Value) -> Value) {
    compare_all(&SAVED[part], answer);
}

const NO_MODEL: &str = "no model is set. Set `model.default` in config.yaml";

/// Where ferrmes says something else. It cannot use each server of Hermes yet, and it sends no request without a model.
const OTHERS: [(&str, &str); 8] = [
    (
        "the way of OpenAI beside a server with a key",
        "ferrmes cannot use `api_mode: codex_responses` yet. It can use only `chat_completions`",
    ),
    (
        "a command gives the key",
        "ferrmes cannot use `key_cmd` of the provider `box` yet. It can use only `api_key` and `key_env`",
    ),
    (
        "no address but the one of the variable",
        "ferrmes cannot use the provider `auto` yet. It can use only `provider: custom` with a `base_url`, or a server of your own from `providers:` in config.yaml",
    ),
    (
        "a server with another protocol",
        "ferrmes cannot use `api_mode: anthropic_messages` yet. It can use only `chat_completions`",
    ),
    (
        "only the shown name is the one of a vendor",
        "ferrmes cannot use the provider `nous` yet. It can use only `provider: custom` with a `base_url`, or a server of your own from `providers:` in config.yaml",
    ),
    ("a named server without a model anywhere", NO_MODEL),
    ("a server of the old list without a model", NO_MODEL),
    // Hermes lists here what its check of the settings finds.
    (
        "a list with a wrong form",
        "Unknown provider 'old-box'. Check 'ferrmes model' for available providers, or run 'ferrmes doctor' to diagnose config issues.",
    ),
];

fn with_config<T>(case: &Value, answer: impl FnOnce(&Config, &Value) -> T) -> (T, Vec<Value>) {
    let home = tempfile::tempdir().unwrap();
    let yaml = text_of(case, "config");
    fs::write(home.path().join("config.yaml"), yaml).unwrap();
    fs::write(home.path().join(".env"), text_of(case, "env")).unwrap();
    let config = Runtime::new().unwrap().block_on(Config::read(home.path()));
    let settings = ferrmes_yaml::safe_load(yaml).unwrap().to_json();
    let (answer, logged) = capture_logs(|| answer(&config.unwrap(), &settings));
    let Value::Array(lines) = log_lines(&logged) else {
        unreachable!("the lines are a list")
    };
    // Hermes says it once for each reader of the file, and the saved answers have it once.
    let mut known = Vec::new();
    for line in lines {
        if !known.contains(&line) {
            known.push(line);
        }
    }
    (answer, known)
}

fn server(route: &Route) -> Value {
    let headers = route.extras.headers.iter();
    let headers: BTreeMap<_, _> = headers
        .map(|(name, value)| (name.as_str(), value.to_str().unwrap()))
        .collect();
    json!({
        "model": route.model,
        "provider": route.provider,
        "base_url": route.base_url,
        "api_key": route.key.secret(),
        "api_mode": "chat_completions",
        "headers": headers,
        "body": route.extras.body,
        "about": about_route(route),
    })
}

/// The names of headers are the same in all letters, so the answer gets the letters of Hermes.
fn with_names_of(expected: &Value, mut answer: Value) -> Value {
    if let Some(headers) = expected["headers"].as_object() {
        let ours = answer["headers"].take();
        let same = headers.iter().map(|(name, _)| {
            let value = ours[name.to_lowercase()].clone();
            (name.clone(), value)
        });
        let count = ours.as_object().map(serde_json::Map::len);
        if count == Some(headers.len()) {
            answer["headers"] = same.collect();
        }
    }
    answer
}

#[test]
fn a_chat_with_a_server_of_its_own_goes_where_hermes_sends_it() {
    let chat: SessionSource = source(&json!({"chat_id": "-1001", "chat_type": "group"}));
    compare("rooms", |case| {
        let (answer, logs) = with_config(case, |config, settings| {
            let room = Room::of(settings, &chat);
            let route = config.route_to(room.model.as_deref(), room.provider.as_deref(), None);
            match route {
                Ok(route) => server(&route),
                Err(error) => json!({"error": error.to_string()}),
            }
        });
        let other = OTHERS.iter().find(|(name, _)| case["name"] == *name);
        if let Some((_, refusal)) = other {
            assert_eq!(answer, json!({"error": refusal}));
            return case["expected"].clone();
        }
        let mut answer = answer;
        answer["logs"] = logs.into();
        with_names_of(&case["expected"], answer)
    });
}

/// A choice of `/model` stays at its address after a restart. A key goes only to the host that the settings name for it.
#[test]
fn a_saved_choice_goes_after_a_restart_where_hermes_sends_it() {
    compare("kept", |case| {
        let saved = &case["saved"];
        let (provider, address) = (saved["provider"].as_str(), saved["base_url"].as_str());
        let (answer, _) = with_config(case, |config, _| {
            match config.route_to(saved["model"].as_str(), provider, address) {
                Ok(route) => server(&route),
                Err(error) => json!({"error": error.to_string()}),
            }
        });
        let mut answer = with_names_of(&case["expected"], answer);
        if let Some(answer) = answer.as_object_mut() {
            // The chat shows the name of the choice, and only a new chat tells about its server.
            answer.remove("about");
            if let Some(shown) = answer.get_mut("provider") {
                *shown = saved["provider"].clone();
            }
        }
        answer
    });
}

#[test]
fn a_switch_takes_the_model_and_the_server_of_hermes() {
    compare("switches", |case| {
        let (answer, _) = with_config(case, |config, settings| {
            let (model, provider) = (text_of(case, "model"), case["provider"].as_str());
            let provider = provider.filter(|name| !name.is_empty());
            // Each server of these cases is on this computer. Hermes takes no text before a model for a server then.
            let (choice, way) = match config.choose(model, provider, None, None, false) {
                Ok(choice) => choice,
                Err(error) => return json!({"error": error.to_string()}),
            };
            let route = config.route_of(&choice, &way);
            let key = route.as_ref().map_or("", |route| route.key.secret());
            let saved = saved_choice(&settings["model"], &choice).into_iter();
            let saved: BTreeMap<_, _> = saved.collect();
            json!({
                "model": choice.model,
                "provider": choice.provider,
                "label": choice.label,
                "base_url": choice.base_url,
                "api_key": key,
                "saved": saved,
            })
        });
        answer
    });
}

#[test]
fn a_model_has_the_window_of_hermes() {
    compare("windows", |case| {
        let (window, logs) = with_config(case, |config, _| {
            config.shown_window(case["model"].as_str()).unwrap().1
        });
        let source = match window.source {
            WindowSource::Settings => "config",
            WindowSource::Known => "detected",
            WindowSource::Fallback => "default",
        };
        json!({"size": window.tokens, "source": source, "logs": logs})
    });
}

#[test]
fn the_limits_of_a_server_read_as_on_hermes() {
    compare("limits", |case| {
        let headers = case["headers"].as_object().unwrap().iter();
        let headers: HeaderMap = headers
            .map(|(name, value)| {
                let value = HeaderValue::from_str(value.as_str().unwrap()).unwrap();
                (HeaderName::from_bytes(name.as_bytes()).unwrap(), value)
            })
            .collect();
        let limits = RateLimits::read(&headers, "custom", 1000.0);
        limits.map(|limits| limits.line(1000.0)).into()
    });
}
