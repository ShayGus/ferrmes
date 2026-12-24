//! The events of an MCP server, on the routes that `tools/mcp/events.py` of Hermes makes. Such a route has an
//! `mcp_event` block.
//!
//! The server also sends messages about the subscription itself. They get their answer here, without the agent.

use serde_json::{Map, Value, json};

use super::template::Event;
use crate::gateway::{
    profiles::http::{Halt, Reply, ask, finish, tell},
    python::{is_true, repr, str_of, write_pretty_json},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Plain},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.webhook_mcp_events:render_mcp_event_prompt",
        &[],
        |call| {
            let (Plain(settings), Plain(payload)) =
                (call.get("route_config")?, call.get("payload")?);
            let event = Event {
                payload: &payload,
                kind: &call.get::<String>("event_type")?,
                route: &call.get::<String>("route_name")?,
            };
            Some(prompt(settings.as_object()?, &event).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook_mcp_events:mcp_event_delivery_id",
        &[],
        |call| {
            let (Plain(settings), Plain(payload)) =
                (call.get("route_config")?, call.get("payload")?);
            Some(delivery_id(settings.as_object()?, &payload).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook_mcp_events:handle_mcp_event_control",
        &[],
        |call| {
            Box::pin(async move {
                let answer = control(&call).await;
                finish(answer.map(|reply| reply.map_or(Value::Null.into(), Answer::from)))
            })
        },
    ),
];

/// The block of the subscription, if this is a route of an MCP server.
/// `gateway.platforms.webhook_mcp_events:_mcp_event` of Hermes.
pub(super) fn subscription(settings: &Map<String, Value>) -> Option<&Map<String, Value>> {
    settings.get("mcp_event")?.as_object()
}

/// The text for the agent, if the template of the route has `{data}`.
///
/// `{data}` can be longer than the other values. It goes into the text last, so that nothing in it is read as a
/// placeholder.
pub(super) fn prompt(settings: &Map<String, Value>, event: &Event<'_>) -> Option<String> {
    subscription(settings)?;
    let payload = event.payload.as_object()?;
    let template = settings.get("prompt")?.as_str()?;
    if !template.contains("{data}") {
        return None;
    }
    let mut data = Vec::new();
    write_pretty_json(&mut data, payload.get("data").unwrap_or(&Value::Null)).ok()?;
    let mut data = String::from_utf8(data).ok()?;
    if let Some((end, _)) = data.char_indices().nth(32_000) {
        let all = with_commas(data.chars().count());
        data.truncate(end);
        data.extend(["\n[truncated: the first 32,000 of ", &all, " characters]"]);
    }
    let parts = template.split("{data}").map(|part| {
        if part.is_empty() {
            String::new()
        } else {
            event.render(part)
        }
    });
    Some(parts.collect::<Vec<_>>().join(&data))
}

/// The number as `f"{number:,}"` writes it.
fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The name of the delivery. The server gives each event a name of its own, and keeps it when it sends the event again.
pub(super) fn delivery_id(settings: &Map<String, Value>, payload: &Value) -> Option<String> {
    subscription(settings)?;
    let id = payload.as_object()?.get("eventId")?.as_str()?;
    (!id.is_empty()).then(|| format!("mcp-event:{id}"))
}

/// Answers a message about the subscription. `None` is an event, which goes on its normal way.
/// `gateway.platforms.webhook_mcp_events:_verification` of Hermes.
/// `gateway.platforms.webhook_mcp_events:_gap` of Hermes.
async fn control(call: &Call) -> Result<Option<Reply>, Halt> {
    let route: String = call.get("route_name").ok_or(Halt::ForPython)?;
    let Some(Plain(settings)) = call.get("route_config") else {
        return Err(Halt::ForPython);
    };
    let Some(Plain(payload)) = call.get("payload") else {
        return Err(Halt::ForPython);
    };
    let settings = settings.as_object().ok_or(Halt::ForPython)?;
    let (Some(subscription), Some(payload)) = (subscription(settings), payload.as_object()) else {
        return Ok(None);
    };
    let text = |name: &str| {
        let text = payload.get(name).and_then(Value::as_str);
        text.filter(|text| !text.is_empty())
    };
    let kind = payload.get("type");
    Ok(match kind.map(Value::as_str) {
        None => {
            keep_cursor(call, &route, text("cursor")).await?;
            None
        }
        Some(Some("verification")) => {
            let challenge = text("challenge").filter(|challenge| challenge.chars().count() <= 512);
            Some(match challenge {
                None => Reply::error(400, "Invalid verification challenge"),
                Some(challenge) => {
                    tracing::info!(
                        "[webhook] MCP event route {route} answered the server's verification challenge"
                    );
                    Reply::new(200, json!({"challenge": challenge}))
                }
            })
        }
        Some(Some("terminated")) => {
            end(call, &route, settings, subscription, payload).await?;
            Some(Reply::new(200, json!({"status": "terminated"})))
        }
        Some(Some("gap")) => {
            keep_cursor(call, &route, text("cursor")).await?;
            tracing::warn!(
                "[webhook] MCP event route {route}: the server skipped events (gap); resuming from a fresh cursor"
            );
            Some(Reply::new(200, json!({"status": "gap"})))
        }
        // A later version of the protocol can have more messages. The answer stops the server from trying again.
        Some(name) => {
            tracing::info!(
                "[webhook] MCP event route {route}: ignoring a control envelope of unknown type {}",
                repr(kind.unwrap_or_default())
            );
            Some(Reply::new(200, json!({"status": "ignored", "type": name})))
        }
    })
}

/// Remembers the place in the list of events. It is not in the settings of the route, because the answer of a run is
/// checked against them.
async fn keep_cursor(call: &Call, route: &str, cursor: Option<&str>) -> Result<(), HermesError> {
    let Some(cursor) = cursor else {
        return Ok(());
    };
    let store = Object::name("gateway.platforms.webhook_mcp_events:_store_cursor");
    ask::<Value>(call, "asyncio:to_thread", json!([store, route, cursor]))
        .await
        .map(drop)
}

/// The server ended the subscription. The route goes away, and the chat of the route gets a note.
/// `gateway.platforms.webhook_mcp_events:_terminated` of Hermes.
async fn end(
    call: &Call,
    route: &str,
    settings: &Map<String, Value>,
    subscription: &Map<String, Value>,
    payload: &Map<String, Value>,
) -> Result<(), HermesError> {
    let part = |of: &Map<String, Value>, name: &str| str_of(of.get(name).unwrap_or_default());
    let error = payload.get("error").filter(|error| error.is_object());
    let error = error.cloned().unwrap_or_else(|| json!({}));
    let remove = Object::name("gateway.platforms.webhook_mcp_events:_remove_route");
    ask::<Value>(call, "asyncio:to_thread", json!([remove, route])).await?;
    let (server, name) = (part(subscription, "server"), part(subscription, "name"));
    tracing::warn!(
        "[webhook] MCP server '{server}' ended event subscription {route} ({name}): {}",
        repr(&error)
    );
    if settings.get("deliver").is_none_or(|target| target == "log") {
        return Ok(());
    }
    let detail = match error.get("message").filter(|text| is_true(text)) {
        Some(text) => str_of(text).chars().take(200).collect(),
        None => "no reason given".to_owned(),
    };
    let code = error.as_object().map(|error| part(error, "code"));
    let notice = format!(
        "MCP server '{server}' ended the subscription to '{name}': {detail} (code {}). Subscribe again to keep \
         receiving these events.",
        code.unwrap_or_default()
    );
    let args = json!([
        notice,
        Object::argument("payload"),
        Object::argument("route_config"),
        route,
        "terminated",
        format!("mcp-terminated:{route}"),
        Object::argument("profile"),
    ]);
    tell::<Value>(call, "adapter", "_handle_deliver_only", args)
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_goes_into_the_text_last_and_has_its_own_limit() {
        let settings = json!({"mcp_event": {}, "prompt": "{name}: {data}!"});
        let settings = settings.as_object().unwrap();
        let text = |data: Value| {
            let payload = json!({"name": "n", "data": data});
            let event = Event {
                payload: &payload,
                kind: "",
                route: "",
            };
            prompt(settings, &event).unwrap()
        };
        assert_eq!(text(json!(["{name}é"])), "n: [\n  \"{name}é\"\n]!");
        let cut = text("é".repeat(1_233_000).into());
        assert!(cut.ends_with("é\n[truncated: the first 32,000 of 1,233,002 characters]!"));
        assert_eq!(cut.matches('é').count(), 31_999);
    }
}
