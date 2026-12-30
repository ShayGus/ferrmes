//! The signed requests produced by webhook test, pending and flush.
//! The CLI always uses the URL of the saved route, including its profile.

use super::super::{
    signature::digest,
    value::{text, truth},
};
use super::{FILE, config, display, store, transport};
use crate::{python::strip, web_client::json::parse, wire_json};
use axum::{
    body::Body,
    http::{Request, request::Builder},
};
use chrono::Utc;
use serde_json::{Value, json};
use std::{path::Path, process::ExitCode};

pub(super) enum Action {
    Test(String),
    Pending,
    Flush,
}

impl Action {
    fn body(&mut self) -> String {
        match self {
            Self::Test(payload) if !payload.is_empty() => std::mem::take(payload),
            Self::Test(_) => wire_json::ascii(&json!({
                "test":true,
                "event_type":"test",
                "message":"Hello from ferrmes webhook test",
                "id":base16ct::lower::encode_string(&rand::random::<[u8;8]>()),
            })),
            Self::Pending => wire_json::ascii(&json!({"action":"status"})),
            Self::Flush => wire_json::ascii(&json!({"action":"flush"})),
        }
    }
}

fn signed(mut request: Builder, route: &Value, body: &[u8]) -> Result<Builder, String> {
    let secret = route["secret"].as_str().unwrap_or_default();
    let mac = |pieces: &[&[u8]]| {
        digest(secret.as_bytes(), pieces)
            .map(|bytes| base16ct::lower::encode_string(&bytes))
            .ok_or("Could not sign webhook request")
    };
    request = match route["signature"].as_str() {
        Some("github") => request
            .header("X-Hub-Signature-256", format!("sha256={}", mac(&[body])?))
            .header("X-GitHub-Event", "test"),
        Some("linear") => request.header("Linear-Signature", mac(&[body])?),
        Some("gitlab") => request
            .header("X-Gitlab-Token", secret)
            .header("X-Gitlab-Event", "test"),
        _ => {
            let stamp = Utc::now().timestamp().to_string();
            let signature = mac(&[stamp.as_bytes(), b".", body])?;
            request
                .header("X-Webhook-Signature-V2", signature)
                .header("X-Webhook-Timestamp", stamp)
        }
    };
    Ok(request)
}

pub(super) struct Post {
    name: String,
    action: Action,
    request: Result<Request<Body>, String>,
    proxies: config::Proxies,
}

impl Post {
    pub(super) fn prepare(
        home: &Path,
        base: &str,
        name: &str,
        mut action: Action,
    ) -> Result<Option<Self>, String> {
        let name = strip(name).to_lowercase();
        let subs = store::object(&home.join(FILE));
        let test = matches!(action, Action::Test(_));
        let Some(route) = subs.get(&name).filter(|route| !route.is_null()) else {
            let absent = format!("  No subscription named '{name}'.");
            if !test {
                return Err(absent);
            }
            println!("{absent}");
            return Ok(None);
        };
        let mut url = display::url(base, &name, route);
        if test {
            println!("  Sending test POST to {url}");
        } else if !route["batch"].is_object() {
            return Err(format!(
                "  Route '{name}' does not batch events (subscribe with --cron-job and --batch-window)."
            ));
        } else {
            url.push_str("/batch");
        }
        let body = action.body();
        let request = Request::post(url)
            .header("Accept-Encoding", "identity")
            .header("Content-Length", body.len())
            .header("User-Agent", "Python-urllib/3.14")
            .header("Content-Type", "application/json");
        let request = signed(request, route, body.as_bytes())?
            .header("Connection", "close")
            .body(Body::from(body))
            .map_err(|e| e.to_string());
        Ok(Some(Self {
            name,
            action,
            request,
            proxies: config::proxies(home),
        }))
    }

    pub(super) async fn send(self) -> ExitCode {
        let answer = match self.request {
            Ok(request) => transport::send(request, &self.proxies).await,
            Err(error) => Err(error),
        };
        let test = matches!(self.action, Action::Test(_));
        let result = answer.and_then(|(status, body)| {
            if test {
                let status = status.map_or_else(|| "None".to_owned(), |s| s.to_string());
                println!("  Response ({status}): {body}");
            } else {
                describe(&self.name, &self.action, &parse(&body)?)?;
            }
            Ok::<_, String>(())
        });
        if let Err(error) = result {
            println!("  Error: {error}");
            println!("  Is the gateway running? (ferrmes gateway run)");
            if !test {
                return ExitCode::FAILURE;
            }
        }
        ExitCode::SUCCESS
    }
}

fn describe(name: &str, action: &Action, state: &Value) -> Result<(), String> {
    if !state.is_object() {
        return Err(format!(
            "'{}' object has no attribute 'get'",
            crate::python::json_type(state)
        ));
    }
    let required = |key: &str| state.get(key).map(text).ok_or_else(|| format!("'{key}'"));
    let running = if truth(&state["running"]) {
        " (a batched run is in progress)"
    } else {
        ""
    };

    if matches!(action, Action::Flush) {
        if truth(&state["started"]) {
            let job = required("cron_job")?;
            let count = required("flushed")?;
            println!("  Started a run of '{job}' with {count} queued event(s).");
        } else if truth(&state["flushed"]) {
            let count = text(&state["flushed"]);
            let job = required("cron_job")?;
            println!(
                "  {count} queued event(s) will start as soon as the current run of '{job}' finishes."
            );
        } else {
            println!("  Nothing queued for '{name}'{running}.");
        }
    } else {
        let pending = required("pending")?;
        let job = required("cron_job")?;
        println!("  {name}: {pending} event(s) waiting for '{job}'{running}");
        match state.get("delivery_ids") {
            None => (),
            Some(Value::Array(ids)) => {
                for id in ids {
                    println!("    - {}", text(id));
                }
            }
            Some(Value::Object(ids)) => {
                for id in ids.keys() {
                    println!("    - {id}");
                }
            }
            Some(Value::String(ids)) => {
                for id in ids.chars() {
                    println!("    - {id}");
                }
            }
            Some(value) => {
                return Err(format!(
                    "'{}' object is not iterable",
                    crate::python::json_type(value)
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn hermes_batch_requires_fields_only_on_the_active_branch() {
    assert!(describe("x", &Action::Pending, &json!({})).is_err());
    assert!(
        describe(
            "x",
            &Action::Pending,
            &json!({"cron_job":"j","pending":2,"delivery_ids":null})
        )
        .is_err()
    );
    assert!(describe("x", &Action::Flush, &json!({"started":true,"cron_job":"j"})).is_err());
    assert!(describe("x", &Action::Flush, &json!({"flushed":0})).is_ok());
}
