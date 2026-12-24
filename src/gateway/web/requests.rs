//! What the way in knows before it lets a client through.
//!
//! `GatewayRuntimeAPI` stays in Python: it works as long as a client is connected, and it sees each message.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    busy::values,
    python::{integer, is_true},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Items, Tuple},
    },
};

const REPLAY: &str = "gateway.run_api:_read_bounded_http_body.<locals>.replay_receive";
const TICKET_PATH: &str = "/api/webapp/socket-ticket";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.run_api:runtime_ready", |call| async {
        let run = Live::argument(call, "runner");
        let state = run.part("session_runtime_descriptor").await?;
        let state: Value = state.call("__getitem__", ["state"]).await?;
        Ok(state == "ready" && !is_true(&run.field("_draining").await?))
    })
    .keeps(KEPT),
    flow!("gateway.run_api:_embedded_chat_enabled", |call| async {
        // Only a dashboard that is loaded can say no.
        let web = Live::name(call, "sys:modules.get");
        let Some(web) = web.make("", ["hermes_cli.web_server"]).await? else {
            return Ok(true);
        };
        let is_on: Option<Value> = web.known_field("_DASHBOARD_EMBEDDED_CHAT_ENABLED").await?;
        Ok(is_on.is_none_or(|is_on| is_true(&is_on)))
    }),
    flow!("gateway.run_api:_restart_wait_read", |call| async {
        let scope = Live::argument(call, "scope");
        let [kind, method, path]: [Value; 3] = values(&scope, &["type", "method", "path"]).await?;
        if kind != "http" {
            return Ok(Value::Bool(false));
        }
        let read = "gateway.drain_control:restart_wait_read";
        let run = scope.given("runner");
        scope.function(read, (run, method, path)).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_api:_read_bounded_http_body",
        |call, limit: usize| async {
            let receive = Live::argument(call, "receive");
            let Some(body) = body(&receive, limit).await? else {
                return Ok(Tuple {
                    items: (None, receive),
                });
            };
            let body = Bytes(body);
            let left = receive.other("builtins:list").part_of("", [[true]]).await?;
            let known = json!({"receive": receive, "left": left, "raw": body});
            let replay = receive.callback(REPLAY, known, &[]).await?;
            let items = (Some(body), replay.unwrap_or(receive));
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    flow!(REPLAY, |call, raw: Bytes| async {
        let left = Live::argument(call, "left");
        if left.length().await? == 0 {
            return left.given("receive").call::<Value>("", ()).await;
        }
        left.call::<()>("clear", ()).await?;
        Ok(json!({"type": "http.request", "body": raw, "more_body": false}))
    })
    .keeps(&["receive", "left"]),
    flow!(
        "gateway.run_api:_restart_wait_socket_ticket",
        |call| async {
            let scope = Live::argument(call, "scope");
            let (allowed, receive) = ticket(&scope).await?;
            let items = (allowed, receive);
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
];

/// The content of a request, or nothing when it is longer than `limit` or when the client went away.
async fn body(receive: &Live<'_>, limit: usize) -> Done<Option<Vec<u8>>> {
    let headers: Option<Vec<Items<Bytes>>> =
        receive.given("scope").call("get", ["headers"]).await?;
    for Items(header) in headers.unwrap_or_default() {
        if let [Bytes(name), Bytes(value)] = header.as_slice()
            && name.eq_ignore_ascii_case(b"content-length")
        {
            let length = str::from_utf8(value).ok().and_then(integer);
            if length.is_none_or(|length| i128::from(length) > limit as i128) {
                return Ok(None);
            }
        }
    }
    let mut body = Vec::new();
    loop {
        let message: Dictionary = receive.call("", ()).await?;
        let kind = message.value("type");
        if kind == "http.disconnect" {
            return Ok(None);
        }
        if kind != "http.request" {
            continue;
        }
        if let Some(part) = message.named("body") {
            let part: Option<Bytes> = serde_json::from_value(part.clone()).ok();
            body.extend(part.map_or_default(|Bytes(part)| part));
        }
        if body.len() > limit {
            return Ok(None);
        }
        if message.some("more_body").is_none() {
            return Ok(Some(body));
        }
    }
}

/// Whether a page may get its key for a connection while the gateway waits for its restart, and how the next function
/// reads the request.
async fn ticket<'a>(scope: &Live<'a>) -> Done<(bool, Live<'a>)> {
    let (run, receive) = (scope.given("runner"), scope.given("receive"));
    let known: [Value; 4] = values(scope, &["type", "method", "path", "query_string"]).await?;
    let [kind, method, path, query] = known;
    if kind != "http" || method != "POST" || path != TICKET_PATH {
        return Ok((false, receive));
    }
    let is_open = "gateway.drain_control:restart_wait_open";
    if !is_true(&scope.function(is_open, [&run]).await?) {
        return Ok((false, receive));
    }
    let limit = "hermes_cli.web_session_sockets:MAX_BATCH_TICKET_BODY_BYTES";
    let limit = scope.other(limit);
    let read = scope.other("gateway.run_api:_read_bounded_http_body");
    let read = read.part_of("", (scope, &receive, limit)).await?;
    let (Some(body), Some(again)) = (read.item(0).await?, read.item(1).await?) else {
        return Ok((false, receive));
    };
    let query: Bytes = serde_json::from_value(query).unwrap_or(Bytes(Vec::new()));
    let query: String = query.0.into_iter().map(char::from).collect();
    let check = scope.other("gateway.drain_control:restart_wait_socket_ticket");
    let named = json!({"body": body});
    let allowed: Value = check
        .call_named("", (run, method, path, query), named)
        .await?;
    Ok(if is_true(&allowed) {
        (true, again)
    } else {
        (false, receive)
    })
}
