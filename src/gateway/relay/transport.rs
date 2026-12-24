//! The line to the connector: this gateway calls it, gives it the messages of the bot, and waits for the answers.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{line, wire::dial_url};
use crate::gateway::{
    commands::step::{Step, except, is_a, log_error, read},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Set, Truth, Tuple},
    },
};

const FILE: &str = "gateway.relay.ws_transport";
/// The connector gives this number when it does not take the proof of the gateway.
pub(super) const NOT_ALLOWED: i64 = 4401;
const CLOSED: &str = "relay transport closed";
const END: &str = "gateway.relay.ws_transport:WebSocketRelayTransport.disconnect.<locals>.<lambda>";
/// A person sees these, so they wait for a new line. Others, such as the sign that the bot writes, do not wait.
const FOR_PEOPLE: [&str; 5] = ["send", "send_media", "follow_up", "edit", "prompt"];
/// The most seconds to wait at the end for answers that are still on the way.
const LAST_WAIT: f64 = 5.0;

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "gateway.relay.ws_transport:_disconnect_drain_grace_s",
        |call, budget_s: Option<f64>| async {
            let any = Live::name(call, "gateway.relay.ws_transport:_env_disconnect_budget_s");
            let budget = match budget_s {
                Some(budget) => budget.max(0.0),
                None => any.call("", ()).await?,
            };
            let limit = any.other("gateway.relay.ws_transport:_TEARDOWN_AWAIT_TIMEOUT_S");
            let limit: f64 = limit.field("").await?;
            Ok((budget - (3.0 * limit + 0.5)).clamp(0.0, LAST_WAIT))
        }
    ),
    flow!(
        "gateway.relay.ws_transport:_env_disconnect_budget_s",
        |call| async {
            let any = Live::name(call, "builtins:float");
            let name = "HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT";
            let given = super::settings::variable(&any, name).await?;
            if given.is_empty() {
                return Ok(5.0);
            }
            match any.call::<f64>("", [given]).await {
                Ok(seconds) => Ok(seconds.max(0.0)),
                Err(error) if is_a(&any, &error, &["builtins:ValueError"]).await? => Ok(5.0),
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "gateway.relay.ws_transport:forget_credentials_refusal",
        |call, url: Option<String>| async {
            let refused = Live::name(call, REFUSED);
            let url = dial_url(&url.unwrap_or_default());
            refused.call::<Value>("discard", [url]).await
        }
    ),
    flow!(
        "gateway.relay.ws_transport:_credentials_missing_message",
        |call| async {
            let read = Live::name(call, "gateway.relay:relay_provision_problem");
            let why: Option<String> = read.call("", ()).await?;
            let why = why.filter(|why| !why.is_empty());
            let why = why.map_or_default(|why| format!(" (last provision error: {why})"));
            Ok(format!(
                "relay not connected: the connector requires per-gateway credentials and none were issued; \
                 self-provision keeps retrying{why}"
            ))
        }
    ),
    line!("connect", |line| async {
        line.call::<Value>("_dial_and_start", ()).await?;
        Ok(true)
    }),
    line!("_dial_and_start", |line| dial(line)),
    line!("_refused_without_credentials", |line| async {
        let names = [
            "_handshake_succeeded",
            "_dialed_without_credentials",
            "_url",
        ];
        let known: Tuple<(Truth, Truth, String)> = read(line, &names).await?;
        let (is_known, is_plain, url) = known.items;
        Ok(!is_known.0 && is_plain.0 && is_refused(line, &url).await?)
    }),
    line!("_credentials_missing", |line| async {
        let why: String = line
            .function(
                "gateway.relay.ws_transport:_credentials_missing_message",
                (),
            )
            .await?;
        let error = own(line, "RelayCredentialsMissing")
            .part_of("", [why])
            .await?;
        if let Some(ready) = line.child("_descriptor_ready").await? {
            if !ready.call::<bool>("done", ()).await? {
                ready.call::<Value>("set_exception", [&error]).await?;
            }
            if !ready.call::<bool>("cancelled", ()).await? {
                ready.call::<Value>("exception", ()).await?;
            }
        }
        Ok(error)
    }),
    line!("_mark_if_credentials_required", |line| async {
        let names = [
            "_handshake_succeeded",
            "_dialed_without_credentials",
            "_url",
        ];
        let known: Tuple<(Truth, Truth, String)> = read(line, &names).await?;
        let (is_known, is_plain, url) = known.items;
        if is_known.0 || !is_plain.0 {
            return Ok(false);
        }
        let code: Value = line.call("_close_code_of", [line.given("exc")]).await?;
        if code != NOT_ALLOWED {
            return Ok(false);
        }
        line.other(REFUSED).call::<Value>("add", [url]).await?;
        Ok(true)
    }),
    line!("_upgrade_headers", |line| async {
        let known: Tuple<(Value, Value)> = read(line, &["_gateway_id", "_upgrade_secret"]).await?;
        let (name, secret) = known.items;
        if !is_true(&name) || !is_true(&secret) {
            return Ok(json!({}));
        }
        let make = "gateway.relay.auth:make_upgrade_token";
        let token: String = line.function(make, (name, secret)).await?;
        Ok(json!({"Authorization": format!("Bearer {token}")}))
    }),
    line!("disconnect", |line, budget_s: Value| async {
        line.set("_closing", true).await?;
        if let Some(waiting) = line.child("_wake_progress").await? {
            waiting.call::<Value>("set", ()).await?;
        }
        let work = end(line, budget_s).await;
        // Each message that still waits must get an answer, also when a cancel came before.
        let closed = line.other("builtins:RuntimeError");
        let closed = closed.part_of("", [CLOSED]).await?;
        let settle = line
            .callback(END, json!({"closed": closed}), &["fut"])
            .await?;
        line.call::<Value>("_fail_pending", [settle]).await?;
        if let Some(idle) = line.child("_going_idle_ack").await?
            && !idle.call::<bool>("done", ()).await?
        {
            idle.call::<Value>("set_exception", [closed]).await?;
        }
        work
    }),
    inner!(END, |call| async {
        let waiting = Live::argument(call, "fut");
        waiting
            .call::<Value>("set_exception", [Live::argument(call, "closed")])
            .await
    }),
    line!("_fail_pending", |line| async {
        let settle = line.given("settle");
        for waiting in open_ones(line).await? {
            settle.call::<Value>("", [waiting]).await?;
        }
        line.call::<Value>("_pending.clear", ()).await
    }),
    flow!(
        "gateway.relay.ws_transport:WebSocketRelayTransport._settle_connection_lost",
        |call| async {
            let waiting = Live::argument(call, "fut");
            let mut result = json!({"success": false, "error": "relay transport connection lost"});
            let order: Option<Value> = waiting.known_field("op").await?;
            // The connector can have the file already, and a second try would show it two times.
            if order.is_some_and(|order| order == "send_media") {
                result["ambiguous"] = json!(true);
            }
            waiting.call::<Value>("set_result", [result]).await
        }
    ),
    line!("handshake", |line| async {
        if let Some(known) = line.child("_descriptor").await? {
            return Ok(known);
        }
        let Some(ready) = line.child("_descriptor_ready").await? else {
            let why = "handshake() called before connect()";
            return Err(HermesError::new("builtins:RuntimeError", why));
        };
        let limit: Value = line.field("_connect_timeout_s").await?;
        own(line, "asyncio.wait_for")
            .part_of_named("", [ready], json!({"timeout": limit}))
            .await
    }),
    line!("descriptor_for_platform", |line, platform: Value| async {
        line.make("_descriptors_by_platform.get", [platform]).await
    }),
    line!("set_inbound_handler", |line| async {
        line.set("_inbound", line.given("handler")).await
    }),
    line!("set_platform_ready_handler", |line| async {
        line.set("_on_platform_ready", line.given("handler")).await
    }),
    line!("is_platform_ready", |line, platform: Value| async {
        let is_closing: Truth = line.field("_closing").await?;
        if is_closing.0 || line.child("_ws").await?.is_none() {
            return Ok(false);
        }
        line.call("_descriptors_by_platform.__contains__", [platform])
            .await
    }),
    line!("set_interrupt_inbound_handler", |line| async {
        line.set("_interrupt_inbound_handler", line.given("handler"))
            .await
    }),
    line!("set_passthrough_handler", |line| async {
        line.set("_passthrough_handler", line.given("handler"))
            .await
    }),
    line!("send_outbound", |line, platform: Value| async {
        let named = json!({"platform": platform});
        line.call_named::<Value>("_request_response", [line.given("action")], named)
            .await
    }),
    line!("send_follow_up", |line, platform: Value| async {
        let named = json!({"platform": platform});
        line.call_named::<Value>("_request_response", [line.given("action")], named)
            .await
    }),
    line!("_bot_id_for", |line, platform: Option<String>| async {
        bot_of(line, platform.as_deref()).await
    }),
    line!("get_chat_info", |line, chat_id: Value| async {
        let order = json!({"op": "get_chat_info", "chat_id": chat_id});
        let answer: Value = line.call("_request_response", [order]).await?;
        let known = answer.get("chat_info").filter(|known| is_true(known));
        let known = known.unwrap_or(&answer);
        Ok(json!({
            "name": known.get("name").unwrap_or(&chat_id), "type": known.get("type").unwrap_or(&json!("dm")),
        }))
    }),
    line!(
        "send_interrupt",
        |line, session_key: Value, reason: Value| async {
            let order = json!({"type": "interrupt", "session_key": session_key, "reason": reason});
            line.call::<Value>("_send", [order]).await
        }
    ),
    line!("go_idle", |line, timeout_s: Value| async {
        if line.child("_ws").await?.is_none() {
            return Ok(false);
        }
        let events = own(line, "asyncio.get_running_loop")
            .part_of("", ())
            .await?;
        let known = events.later("create_future", ()).await?;
        line.set("_going_idle_ack", known).await?;
        let work = async {
            line.call::<Value>("_send", [json!({"type": "going_idle"})])
                .await?;
            let known = line.child("_going_idle_ack").await?;
            own(line, "asyncio.wait_for")
                .call_named::<Value>("", [known], json!({"timeout": timeout_s}))
                .await
        };
        let done = work.await;
        line.set("_going_idle_ack", Value::Null).await?;
        Ok(except(done)?.is_ok())
    }),
    line!("go_dormant", |line, timeout_s: Value| async {
        if line.child("_ws").await?.is_none() {
            return Ok(false);
        }
        let named = json!({"timeout_s": timeout_s});
        let is_known: Truth = line.call_named("go_idle", (), named).await?;
        if !is_known.0 {
            return Ok(false);
        }
        line.set("_dormant", true).await?;
        line.set("_wake_pending", true).await?;
        let turn: Value = line.field("_dial_generation").await?;
        line.set("_dormant_generation", turn).await?;
        line.call::<Value>("_wake_progress.clear", ()).await?;
        let limit: f64 = own(line, "_TEARDOWN_AWAIT_TIMEOUT_S").field("").await?;
        let close = async {
            let close = line.later("_ws.close", ()).await?;
            own(line, "asyncio.wait_for")
                .call_named::<Value>("", [close], json!({"timeout": limit}))
                .await
        };
        if let Err(error) = except(close.await)? {
            let text = "relay go_dormant: ws.close() raised or timed out";
            log_error(line, FILE, "debug", text, &error).await?;
        }
        Ok(true)
    }),
    line!("_send_inbound_ack", |line, buffer_id: Value| async {
        let order = json!({"type": "inbound_ack", "bufferId": buffer_id});
        if except(line.call::<Value>("_send", [order]).await)?.is_err() {
            let name = str_of(&buffer_id);
            tracing::debug!("relay: inbound_ack send failed for {name}");
        }
        Ok(())
    }),
    line!(
        "_wait_for_reconnect",
        |line, platform: Option<String>, action: Map<String, Value>| async {
            wait_for_the_line(line, platform, &action).await
        }
    ),
    line!(
        "_request_response",
        |line, platform: Option<String>| async { ask(line, platform).await }
    ),
    line!("_send", |line| async {
        let Some(socket) = line.child("_ws").await? else {
            let why = "relay transport not connected";
            return Err(HermesError::new("builtins:RuntimeError", why));
        };
        let count: i64 = line.field("write_attempts").await?;
        line.set("write_attempts", count + 1).await?;
        let text: String = line.function("json:dumps", [line.given("frame")]).await?;
        socket.call::<Value>("send", [text + "\n"]).await
    }),
];

/// The connectors that said that this gateway must have a secret.
const REFUSED: &str = "gateway.relay.ws_transport:_CREDENTIALS_REQUIRED_URLS";

/// A name that the file of Hermes sees.
pub(super) fn own<'a>(line: &Live<'a>, name: &str) -> Live<'a> {
    line.other(&format!("{FILE}:{name}"))
}

pub(super) async fn is_refused(line: &Live<'_>, url: &str) -> Step<bool> {
    let refused: Set<String> = line.other(REFUSED).field("").await?;
    Ok(refused.items.iter().any(|known| known == url))
}

/// The error that says that the gateway has no secret yet.
pub(super) async fn no_secret(line: &Live<'_>) -> Step<HermesError> {
    let error = line.part_of("_credentials_missing", ()).await?;
    Ok(HermesError::made(
        "gateway.relay.transport:RelayCredentialsMissing",
        &error,
    ))
}

/// Starts a method that works beside this one.
pub(super) async fn start<'a>(line: &Live<'a>, method: &str, name: &str) -> Step<Option<Live<'a>>> {
    let work = line.later(method, ()).await?;
    own(line, "asyncio")
        .later_named("create_task", [work], json!({"name": name}))
        .await
}

/// The messages that still wait for their answer.
async fn open_ones<'a>(line: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let all = line.part_of("_pending.values", ()).await?;
    let all = line.other("builtins:list").part_of("", [all]).await?;
    let mut open = Vec::new();
    for index in 0..all.length().await? {
        if let Some(waiting) = all.item(index).await?
            && !waiting.call::<bool>("done", ()).await?
        {
            open.push(waiting);
        }
    }
    Ok(open)
}

/// Calls the connector, and tells it the name of each bot that this gateway wants.
async fn dial(line: &Live<'_>) -> Step<()> {
    let headers: Map<String, Value> = line.call("_upgrade_headers", ()).await?;
    let known: Tuple<(String, Truth)> = read(line, &["_url", "_handshake_succeeded"]).await?;
    let (url, was_known) = known.items;
    if headers.is_empty() && !was_known.0 && is_refused(line, &url).await? {
        let why: String = own(line, "_credentials_missing_message")
            .call("", ())
            .await?;
        let class = "gateway.relay.transport:RelayCredentialsMissing";
        return Err(HermesError::new(class, why));
    }
    if !headers.is_empty() {
        let check = own(line, "require_tls_or_loopback")
            .call::<Value>("", [&url])
            .await;
        if let Err(error) = check {
            if !is_a(line, &error, &["builtins:ValueError"]).await? {
                return Err(error);
            }
            let why = error.text();
            let why = format!("relay not dialed with credentials: GATEWAY_RELAY_URL {why}");
            return Err(HermesError::new("builtins:ConnectionError", why).because(&error));
        }
    }
    line.set("_dialed_without_credentials", headers.is_empty())
        .await?;
    // Somebody can still wait for the connector since an earlier call. This call answers that one too.
    let is_waiting = match line.child("_descriptor_ready").await? {
        Some(ready) => !ready.call::<bool>("done", ()).await?,
        None => false,
    };
    if !is_waiting {
        let events = own(line, "asyncio.get_running_loop")
            .part_of("", ())
            .await?;
        let ready = events.later("create_future", ()).await?;
        line.set("_descriptor_ready", ready).await?;
    }
    let turn = line.field::<i64>("_dial_generation").await? + 1;
    line.set("_dial_generation", turn).await?;
    line.set("_descriptor", Value::Null).await?;
    line.set("_descriptors_by_platform", json!({})).await?;
    let mut named = json!({"ping_interval": 30, "ping_timeout": 60, "happy_eyeballs_delay": 0.25});
    let mut connect = "websockets.connect";
    if !headers.is_empty() {
        named["additional_headers"] = json!(headers);
        named["create_connection"] = json!(Object::name(
            "gateway.relay.ws_transport:_TlsOrLoopbackHops"
        ));
        if url.to_lowercase().starts_with("ws://") {
            // Only this computer is allowed without a lock, so no proxy may come between.
            connect = "_LoopbackConnect";
        }
    }
    let socket = own(line, connect).make_named("", [&url], named).await?;
    line.set("_ws", socket).await?;
    if line.field::<Truth>("_auth_retry_pending").await?.0 {
        line.set("_auth_retry_generation", turn).await?;
        line.set("_auth_retry_pending", false).await?;
    }
    let reader = start(line, "_read_loop", "relay-ws-reader").await?;
    line.set("_reader", reader).await?;
    for (platform, bot) in bots(line).await? {
        hello(line, &platform, &bot).await?;
    }
    if line.call::<bool>("_reader.done", ()).await? {
        if line
            .call::<Truth>("_refused_without_credentials", ())
            .await?
            .0
        {
            return Err(no_secret(line).await?);
        }
        let why = "relay ws closed during hello";
        return Err(HermesError::new("builtins:ConnectionError", why));
    }
    Ok(())
}

/// The bots behind the connector: the name of the app and the number of the bot.
pub(super) async fn bots(line: &Live<'_>) -> Step<Vec<(String, String)>> {
    let bots: Vec<Tuple<(String, String)>> = line.field("_identities").await?;
    Ok(bots.into_iter().map(|bot| bot.items).collect())
}

/// Tells the connector about one bot. Discord also needs the list of the commands, as the connector has its login.
async fn hello(line: &Live<'_>, platform: &str, bot: &str) -> Step<()> {
    let mut order = json!({"type": "hello", "platform": platform, "botId": bot});
    if platform == "discord" {
        let make = "gateway.relay.command_manifest:build_relay_command_manifest";
        match except(line.function::<Value>(make, ()).await)? {
            Ok(commands) => order["command_manifest"] = commands,
            Err(error) => {
                let text = "relay command manifest build failed";
                log_error(line, FILE, "debug", text, &error).await?;
            }
        }
    }
    let Err(error) = except(line.call::<Value>("_send", [order]).await)? else {
        return Ok(());
    };
    let ask = line.call::<Truth>("_mark_if_credentials_required", [&error]);
    if ask.await?.0
        || line
            .call::<Truth>("_refused_without_credentials", ())
            .await?
            .0
    {
        return Err(no_secret(line).await?.because(&error));
    }
    Err(error)
}

/// Closes the line. The answers on the way get a little time first.
async fn end(line: &Live<'_>, budget: Value) -> Step<()> {
    let waiting = open_ones(line).await?;
    if !waiting.is_empty() {
        let time: f64 = own(line, "_disconnect_drain_grace_s")
            .call("", [budget])
            .await?;
        if time > 0.0 {
            let wait = own(line, "asyncio.wait");
            let wait = wait.make_named("", [&waiting], json!({"timeout": time}));
            except(wait.await)?.ok();
        }
    }
    let wait = own(line, "_await_bounded");
    for name in ["_supervisor", "_auth_retry", "_reader"] {
        if let Some(task) = line.child(name).await? {
            task.call::<Value>("cancel", ()).await?;
            wait.call::<Value>("", [task]).await?;
            line.set(name, Value::Null).await?;
        }
    }
    if let Some(socket) = line.child("_ws").await? {
        let close = socket.later("close", ()).await?;
        wait.call::<Value>("", [close]).await?;
        line.set("_ws", Value::Null).await?;
    }
    Ok(())
}

/// The number of the bot of this app, or nothing when the connector does not have it for this gateway.
async fn bot_of(line: &Live<'_>, platform: Option<&str>) -> Step<Option<String>> {
    let Some(platform) = platform.filter(|platform| !platform.is_empty()) else {
        return Ok(None);
    };
    let bot = bots(line)
        .await?
        .into_iter()
        .find(|(name, _)| name == platform);
    Ok(bot.map(|(_, number)| number))
}

/// Waits until the connector knows this gateway again, before something goes over the line. The result is whether it
/// does.
async fn wait_for_the_line(
    line: &Live<'_>,
    platform: Option<String>,
    action: &Map<String, Value>,
) -> Step<bool> {
    let platform = if bot_of(line, platform.as_deref()).await?.is_some() {
        platform
    } else {
        bots(line).await?.into_iter().next().map(|(name, _)| name)
    };
    let platform = platform.unwrap_or_default();
    let mut limit: f64 = own(line, "_WAKE_RECONNECT_WAIT_S").field("").await?;
    let is_waking = line.field::<Truth>("_wake_pending").await?.0;
    if !is_waking {
        let order = action.get("op").filter(|order| is_true(order)).map(str_of);
        let order = order.unwrap_or_default();
        let is_last = order == "draft" && action.get("final").is_some_and(is_true);
        if !is_last && !FOR_PEOPLE.contains(&order.as_str()) {
            return Ok(true);
        }
        let served: Set<String> = line.field("_served_platforms").await?;
        if !served.items.contains(&platform)
            || line
                .call::<Truth>("is_platform_ready", [&platform])
                .await?
                .0
        {
            return Ok(true);
        }
        limit = limit.min(line.field("_outbound_timeout_s").await?);
    }
    let work = async {
        loop {
            let names = [
                "_closing",
                "_auth_revoked",
                "_dial_generation",
                "_dormant_generation",
                "_wake_pending",
            ];
            let known: Tuple<(Truth, Truth, i64, i64, Truth)> = read(line, &names).await?;
            let (is_closing, is_revoked, turn, old, is_pending) = known.items;
            if is_closing.0 || is_revoked.0 {
                return Ok(false);
            }
            let is_new = turn != old && line.child("_ws").await?.is_some();
            let has = "_descriptors_by_platform.__contains__";
            if is_new && line.call::<bool>(has, [&platform]).await? {
                return Ok(true);
            }
            if is_waking && !is_pending.0 {
                return Ok(false);
            }
            line.call::<Value>("_wake_progress.clear", ()).await?;
            line.call::<Value>("_wake_progress.wait", ()).await?;
        }
    };
    match own(line, "asyncio.timeout").within("", [limit], work).await {
        Err(error) if is_a(line, &error, &["builtins:TimeoutError"]).await? => Ok(false),
        result => result,
    }
}

/// An answer for the caller that nothing went over the line.
fn not_sent(why: &str) -> Value {
    json!({"success": false, "error": why})
}

/// Gives the connector something to do and waits for its answer.
async fn ask(line: &Live<'_>, platform: Option<String>) -> Step<Value> {
    let action = line.given("action");
    if line.field::<Truth>("_closing").await?.0 {
        return Ok(not_sent(CLOSED));
    }
    let known: Tuple<(Truth, Truth)> = read(line, &["_wake_pending", "_reconnect"]).await?;
    let (is_pending, can_call) = known.items;
    let mut is_ready = true;
    if is_pending.0 || can_call.0 {
        let wait = line.call::<Truth>("_wait_for_reconnect", (&platform, &action));
        is_ready = can_call.0 && wait.await?.0;
    }
    let known: Tuple<(Truth, Truth)> = read(line, &["_closing", "_auth_revoked"]).await?;
    let (is_closing, is_revoked) = known.items;
    if is_closing.0 {
        return Ok(not_sent(CLOSED));
    }
    if !is_ready || is_revoked.0 || line.child("_ws").await?.is_none() {
        return Ok(not_sent("relay transport not connected"));
    }
    let id = Uuid::new_v4().simple().to_string();
    let order: Option<Value> = action.call("get", ["op"]).await?;
    let order = order.filter(is_true).as_ref().map_or_default(str_of);
    let events = own(line, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    let waiting = own(line, "_PendingRequest");
    let waiting = waiting
        .later_named("", [order], json!({"loop": events}))
        .await?;
    line.put("_pending", &id, &waiting).await?;
    let mut frame = json!({"type": "outbound", "requestId": id, "action": action});
    let work = async {
        if let Some(platform) = platform.filter(|platform| !platform.is_empty()) {
            let bot: Option<String> = line.call("_bot_id_for", [&platform]).await?;
            frame["platform"] = json!(platform);
            if let Some(bot) = bot.filter(|bot| !bot.is_empty()) {
                frame["botId"] = json!(bot);
            }
        }
        line.call::<Value>("_send", [frame]).await
    };
    let answer = match work.await {
        Ok(_) => {
            let answer = async {
                let limit: Value = line.field("_outbound_timeout_s").await?;
                own(line, "asyncio.wait_for")
                    .call_named::<Value>("", [&waiting], json!({"timeout": limit}))
                    .await
            };
            result_of(line, answer.await, true).await
        }
        Err(error) => result_of(line, Err(error), false).await,
    };
    line.later("_pending.pop", (id, Value::Null)).await?;
    answer
}

/// The answer of the connector. Without one, the message can still be there when it went over the line.
async fn result_of(line: &Live<'_>, answer: Step<Value>, was_sent: bool) -> Step<Value> {
    let error = match except(answer)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if is_a(line, &error, &["builtins:TimeoutError"]).await? {
        return Ok(
            json!({"success": false, "error": "relay outbound timed out", "ambiguous": true}),
        );
    }
    log_error(line, FILE, "debug", "relay outbound send failed", &error).await?;
    let mut answer = not_sent(&format!("relay send failed: {}", error.text()));
    if was_sent {
        answer["ambiguous"] = json!(true);
    }
    Ok(answer)
}
