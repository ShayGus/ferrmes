//! The start and the end of the webhooks: the addresses that take events, and the socket for them.

use serde_json::{Value, json};

use crate::gateway::{
    profiles::{
        http::{ask, is_a, later, made, part_of, text_of, together},
        served::{and_then_always, own},
    },
    python::{is_true, str_of},
    rules::{Answer, Call, HermesError, Rule, live::Live, values::Object},
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter.connect",
        &[],
        |call| Box::pin(async move { Some(Answer::result(connect(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter.disconnect",
        &[],
        |call| Box::pin(async move { Some(Answer::result(disconnect(&call).await)) }),
    ),
];

const RUNNER: &str = "_runner";

/// The addresses, each also for a named profile. The last one takes what other apps of a profile get. The order counts,
/// because the first one that fits takes the request.
const DOORS: [(&str, &str, &str); 6] = [
    ("GET", "/health", "_handle_health"),
    ("POST", "/webhooks/{route_name}", "_handle_webhook"),
    (
        "POST",
        "/webhooks/{route_name}/batch",
        "_handle_batch_control",
    ),
    (
        "POST",
        "/p/{profile}/webhooks/{route_name}/batch",
        "_handle_batch_control",
    ),
    (
        "POST",
        "/p/{profile}/webhooks/{route_name}",
        "_handle_webhook",
    ),
    ("*", "/p/{profile}/{tail:.*}", "_handle_profile_ingress"),
];

async fn connect(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    own.call::<Value>("_reload_dynamic_routes", ()).await?;
    // A route without a good secret stops the start.
    let [names, routes] =
        ["_routes.keys", "_routes.values"].map(|part| later(&own, part, json!([]), json!({})));
    let check = json!([part_of(&own, "_validate_route"), names, routes]);
    let check = made("builtins:list", json!([made("builtins:map", check)]));
    together(call, vec![check]).await?;
    // The most bytes count for each way to read a body, also when the sender names no length.
    let largest = json!({"client_max_size": part_of(&own, "_max_body_bytes")});
    let app = Live::name(call, "gateway.platforms.webhook:web.Application")
        .part_of_named("", (), largest)
        .await?;
    let doors = DOORS.map(|(method, path, handler)| {
        let door = match method {
            "GET" => json!([path, part_of(&own, handler)]),
            method => json!([method, path, part_of(&own, handler)]),
        };
        // An address for GET takes HEAD too.
        let add = if method == "GET" {
            "add_get"
        } else {
            "add_route"
        };
        later(&app, &format!("router.{add}"), door, json!({}))
    });
    together(call, doors.into()).await?;
    let runner = Live::name(call, "gateway.platforms.webhook:web.AppRunner")
        .part_of("", [&app])
        .await?;
    own.set(RUNNER, &runner).await?;
    runner.call::<Value>("setup", ()).await?;
    let (host, port): (Value, Value) = (own.field("_host").await?, own.field("_port").await?);
    let shown = |other: &str| {
        if is_true(&host) {
            str_of(&host)
        } else {
            other.to_owned()
        }
    };
    let start = Live::name(call, "gateway.platforms.webhook:start_tcp_site");
    let tag = json!({"log_tag": "webhook"});
    let start = start.call_named::<Value>("", json!([runner, host, port]), tag);
    if let Err(error) = start.await {
        if !is_a(call, &error, Object::name("builtins:OSError")).await {
            return Err(error);
        }
        runner.call::<Value>("cleanup", ()).await?;
        own.set(RUNNER, Value::Null).await?;
        let (host, why) = (
            shown("all IPv4+IPv6 interfaces"),
            text_of(call, &error).await,
        );
        tracing::error!(
            "[webhook] Could not bind {host}:{port}: {why}. Set a different host or port in config.yaml under \
             platforms.webhook.extra."
        );
        return Ok(false);
    }
    let address = "gateway.platforms.shared_ingress:listener_base_url";
    let address = json!({"listener_base": made(address, json!([host, port]))});
    own.call_named::<Value>("_mark_connected", (), address)
        .await?;
    let keys = later(&own, "_routes.keys", json!([]), json!({}));
    let names: Vec<Value> = ask(call, "builtins:list", json!([keys])).await?;
    let names: Vec<_> = names.iter().map(str_of).collect();
    let names = if names.is_empty() {
        "(none configured)".to_owned()
    } else {
        names.join(", ")
    };
    let host = shown("* (all interfaces, IPv4+IPv6)");
    tracing::info!("[webhook] Listening on {host}:{port} — routes: {names}");
    own.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Closes the socket first, so that no new event comes. The events that wait still go to the agent.
async fn disconnect(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let runner = own.child(RUNNER).await?;
    own.set(RUNNER, Value::Null).await?;
    let close = async {
        if let Some(runner) = runner {
            runner.call::<Value>("cleanup", ()).await?;
        }
        Ok(Value::Null)
    };
    let end = async {
        for step in [
            "_coalescer.flush",
            "_batcher.flush_all",
            "_mark_disconnected",
        ] {
            own.call::<Value>(step, ()).await?;
        }
        tracing::info!("[webhook] Disconnected");
        Ok(())
    };
    and_then_always(close, end).await
}
