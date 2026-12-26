//! MCP event control envelopes. Cursors live beside the subscription,
//! so their rotation cannot change the admitted route digest.

use super::{
    Adapter, Incoming, Route,
    http::{problem, reply},
    receipts::publish,
    routes,
    signature::Identity,
    store::{lock, object},
    value::{pretty, repr, text},
};
use axum::{http::StatusCode, response::Response};
use serde_json::{Value, json};
use std::{io, path::Path, sync::Arc};
use tokio::task::spawn_blocking;
use tracing::{error, info, warn};

const LOG: &str = "gateway.platforms.webhook_mcp_events";
const STATE: &str = "mcp_event_subscriptions.json";

fn update(home: &Path, name: &str, cursor: Option<&str>) -> io::Result<()> {
    let path = home.join(STATE);
    let _lock = lock(home)?;
    let mut state = object(&path);
    state.retain(|_, value| value.is_object());
    let subscriptions = home.join(routes::FILE);
    let mut routes = object(&subscriptions);
    if let Some(value) = cursor {
        if !routes.get(name).is_some_and(|r| r["mcp_event"].is_object())
            || state.get(name).is_some_and(|v| v["cursor"] == value)
        {
            return Ok(());
        }
        state.entry(name).or_insert_with(|| json!({}))["cursor"] = json!(value);
    } else {
        routes.shift_remove(name);
        publish(&subscriptions, &pretty(&Value::Object(routes), false))?;
        if state.shift_remove(name).is_none() {
            return Ok(());
        }
    }
    publish(&path, &pretty(&Value::Object(state), false))
}

impl Adapter {
    pub(super) async fn control(&self, route: &Arc<Route>, payload: &Value) -> Option<Response> {
        let config = &route.config["mcp_event"];
        if !config.is_object() || !payload.is_object() {
            return None;
        }
        let kind = payload["type"].as_str();
        let name = &route.name;
        if kind == Some("verification") {
            let Some(challenge) = payload["challenge"]
                .as_str()
                .filter(|s| !s.is_empty() && s.chars().count() <= 512)
            else {
                return Some(problem(
                    StatusCode::BAD_REQUEST,
                    "Invalid verification challenge",
                ));
            };
            info!(target:LOG,"[webhook] MCP event route {name} answered the server's verification challenge");
            return Some(reply(StatusCode::OK, &json!({"challenge":challenge})));
        }
        let cursor = payload["cursor"].as_str().filter(|s| !s.is_empty());
        if kind == Some("terminated")
            || ((payload.get("type").is_none() || kind == Some("gap")) && cursor.is_some())
        {
            let home = self.settings.home.clone();
            let key = name.clone();
            let value = if kind == Some("terminated") {
                None
            } else {
                cursor.map(str::to_owned)
            };
            if !matches!(
                spawn_blocking(move || update(&home, &key, value.as_deref())).await,
                Ok(Ok(()))
            ) {
                error!(target:LOG,"[webhook] Failed to update MCP event state for {name}");
                return Some(super::http::server_error());
            }
        }
        match kind {
            Some("gap") => {
                warn!(target:LOG,"[webhook] MCP event route {name}: the server skipped events (gap); resuming from a fresh cursor");
                Some(reply(StatusCode::OK, &json!({"status":"gap"})))
            }
            Some("terminated") => {
                let error = payload
                    .get("error")
                    .filter(|v| v.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let server = text(&config["server"]);
                let event = text(&config["name"]);
                warn!(target:LOG,"[webhook] MCP server '{server}' ended event subscription {name} ({event}): {}",repr(&error));
                if route.config.get("deliver").is_some_and(|v| v != "log") {
                    let detail = error["message"]
                        .as_str()
                        .filter(|m| !m.is_empty())
                        .unwrap_or("no reason given")
                        .chars()
                        .take(200)
                        .collect::<String>();
                    let prompt = format!(
                        "MCP server '{server}' ended the subscription to '{event}': {detail} (code {}). Subscribe again to keep receiving these events.",
                        text(&error["code"])
                    );
                    let notice = Incoming {
                        route: Arc::clone(route),
                        id: Identity {
                            id: format!("mcp-terminated:{name}"),
                            previous: None,
                        },
                        event: json!("terminated"),
                        payload: payload.clone(),
                        prompt,
                    };
                    let _response = self.direct(&notice).await;
                }
                Some(reply(StatusCode::OK, &json!({"status":"terminated"})))
            }
            _ if payload.get("type").is_some() => {
                info!(target:LOG,"[webhook] MCP event route {name}: ignoring a control envelope of unknown type {}",repr(&payload["type"]));
                Some(reply(
                    StatusCode::OK,
                    &json!({"status":"ignored","type":kind}),
                ))
            }
            _ => None,
        }
    }
}
