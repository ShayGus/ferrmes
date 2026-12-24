//! What comes from the connector over the line, and the new call when the line breaks.

use serde_json::{Map, Value, json};

use super::{
    line,
    transport::{NOT_ALLOWED, bots, own, start},
    wire::{event, passed_on},
};
use crate::gateway::{
    commands::step::{Step, except, is_a, log_error, read},
    python::{NoValue, is_true, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Truth, Tuple},
    },
};

const FILE: &str = "gateway.relay.ws_transport";
/// The connector gives this reason when the proof of the gateway is too old. A new one works then.
const TOO_OLD: &str = "expired";
const TAKEN: &str =
    "gateway.relay.ws_transport:WebSocketRelayTransport._on_inbound.<locals>.<lambda>";
const NOT_TAKEN: &str = "relay: inbound handler failed; frame left unacknowledged";

/// What comes over the line, as one object.
type Frame = Map<String, Value>;

pub(in crate::gateway) const RULES: &[Rule] = &[
    line!("_read_loop", |line| async {
        let socket = line.child("_ws").await?;
        let turn: i64 = line.field("_dial_generation").await?;
        let work = read_and_go_on(line, socket.as_ref(), turn).await;
        // Without this reader nobody gives the open orders an answer, so they end here, also after a cancel.
        line.call::<Value>("_detach_reader_socket", [&socket])
            .await?;
        let settle = line.part("_settle_connection_lost").await?;
        line.call::<Value>("_fail_pending", [settle]).await?;
        work
    }),
    line!("_detach_reader_socket", |line| async {
        let is_same = match (line.child("_ws").await?, line.given_or_none("ws")) {
            (Some(now), Some(ended)) => now.same(&ended).await?,
            (None, None) => true,
            _ => false,
        };
        if !is_same || line.field::<Truth>("_closing").await?.0 {
            return Ok(());
        }
        line.set("_ws", Value::Null).await?;
        let known: Tuple<(Truth, Truth)> = read(line, &["_wake_pending", "_dormant"]).await?;
        let (is_waking, is_asleep) = known.items;
        if is_waking.0 && !is_asleep.0 {
            line.set("_wake_pending", false).await?;
            line.call::<Value>("_wake_progress.set", ()).await?;
        }
        Ok(())
    }),
    line!("_note_connection_ended", |line, generation: Value| async {
        let code = match line.given_or_none("ws") {
            Some(socket) => socket.known_field::<Value>("close_code").await?,
            None => None,
        };
        let code = code.filter(Value::is_i64);
        line.call::<Value>("_redial.connection_down", (generation, code))
            .await
    }),
    line!("_dialer_running", |line| async {
        for name in ["_supervisor", "_auth_retry"] {
            if let Some(task) = line.child(name).await?
                && !task.call::<Truth>("done", ()).await?.0
            {
                return Ok(true);
            }
        }
        Ok(false)
    }),
    flow!(
        "gateway.relay.ws_transport:WebSocketRelayTransport._close_code_of",
        |call| async {
            let error = Live::argument(call, "exc");
            first_of(&error, ["rcvd.code", "sent.code", "code"], Value::is_i64).await
        }
    ),
    flow!(
        "gateway.relay.ws_transport:WebSocketRelayTransport._close_reason_of",
        |call| async {
            let error = Live::argument(call, "exc");
            let places = ["rcvd.reason", "sent.reason", "reason"];
            first_of(&error, places, Value::is_string).await
        }
    ),
    line!("_redial_with_fresh_token", |line| async {
        if line.field::<Truth>("_closing").await?.0 {
            return Ok(());
        }
        let Err(error) = except(line.call::<Value>("_dial_and_start", ()).await)? else {
            tracing::info!("relay ws re-dialed with a fresh upgrade token after 4401");
            return Ok(());
        };
        if line.field::<Truth>("_closing").await?.0 {
            return Ok(());
        }
        let is_final = line.call::<Truth>("_latch_if_fresh_token_refused", [&error]);
        if is_final.await?.0 {
            return Ok(());
        }
        tracing::warn!("relay ws fresh-token re-dial failed: {}", error.text());
        let is_calling = match line.child("_supervisor").await? {
            Some(task) => !task.call::<Truth>("done", ()).await?.0,
            None => false,
        };
        if !is_calling && line.field::<Truth>("_reconnect").await?.0 {
            call_again(line).await?;
        }
        Ok(())
    }),
    line!("_latch_if_fresh_token_refused", |line| async {
        let error = line.given("exc");
        if !line.field::<Truth>("_auth_retry_pending").await?.0
            || line.call::<Value>("_close_code_of", [&error]).await? != NOT_ALLOWED
        {
            return Ok(false);
        }
        line.set("_auth_retry_pending", false).await?;
        if line.call::<Value>("_close_reason_of", [error]).await? == TOO_OLD {
            return Ok(false);
        }
        refuse(line).await?;
        tracing::warn!(
            "relay ws fresh-token re-dial rejected with 4401 — treating as a revoked relay credential (opt-out); not \
             reconnecting"
        );
        Ok(true)
    }),
    line!("_reconnect_loop", |line| call_until_it_works(line)),
    line!("hold_redial", |line| async {
        line.call::<Value>("_redial_release.clear", ()).await?;
        line.set("_redial_held", true).await
    }),
    line!("release_redial", |line| async {
        line.set("_redial_held", false).await?;
        line.call::<Value>("_redial_release.set", ()).await
    }),
    line!("_await_redial_hold", |line| async {
        if !line.field::<Truth>("_redial_held").await?.0 {
            return Ok(());
        }
        let work = async {
            let limit: Value = line.field("_redial_hold_max_s").await?;
            let free = line.later("_redial_release.wait", ()).await?;
            own(line, "asyncio.wait_for")
                .call_named::<Value>("", [free], json!({"timeout": limit}))
                .await
        };
        let done = work.await;
        line.set("_redial_held", false).await?;
        line.call::<Value>("_redial_release.clear", ()).await?;
        match done {
            Err(error) if is_a(line, &error, &["builtins:TimeoutError"]).await? => {
                tracing::info!("relay: brokered suspend did not land, reconnecting");
                Ok(())
            }
            done => done.map(|_| ()),
        }
    }),
    flow!(
        "gateway.relay.ws_transport:WebSocketRelayTransport._handle_frame",
        |call, line: String| async move { take(&Live::argument(call, "self"), &line).await }
    ),
    line!("_on_descriptor", |line, frame: Frame| async {
        ready(line, &frame).await
    }),
    line!("_on_inbound", |line, frame: Frame| async {
        message(line, &frame).await
    }),
    line!("_ack_admitted", |line, buffer_id: Value| async {
        let work = line.given("admission");
        if work.call::<Truth>("cancelled", ()).await?.0 {
            return Ok(());
        }
        if let Some(error) = work.make("exception", ()).await? {
            let named = json!({"exc_info": error});
            own(line, "logger")
                .call_named::<Value>("error", [NOT_TAKEN], named)
                .await?;
            return Ok(());
        }
        if !is_true(&buffer_id) {
            return Ok(());
        }
        let work = line.later("_send_inbound_ack", [str_of(&buffer_id)]);
        let task = own(line, "asyncio").later("create_task", [work.await?]);
        let Some(task) = task.await? else {
            return Ok(());
        };
        line.call::<Value>("_inbound_acks.add", [&task]).await?;
        let forget = line.part("_inbound_acks.discard").await?;
        task.call::<Value>("add_done_callback", [forget]).await?;
        Ok(())
    }),
    inner!(TAKEN, |call, buffer_id: Value| async {
        let line = Live::argument(call, "self");
        line.call::<Value>("_ack_admitted", (Live::argument(call, "done"), buffer_id))
            .await
    }),
    line!("_on_going_idle_ack", |line| may_sleep(line)),
    line!("_on_outbound_result", |line, frame: Frame| async {
        answer(line, &frame).await
    }),
    line!("_on_interrupt_inbound", |line, frame: Frame| async {
        stop(line, &frame).await
    }),
    line!("_on_passthrough_forward", |line, frame: Frame| async {
        request(line, &frame).await
    }),
];

/// Reads until the line breaks, and calls again when that can help.
async fn read_and_go_on(line: &Live<'_>, socket: Option<&Live<'_>>, turn: i64) -> Step<()> {
    let Some(socket) = socket else {
        tracing::error!("relay ws read loop started with no socket");
        return Ok(());
    };
    let mut needs_secret = false;
    let mut needs_new_proof = false;
    if let Err(error) = except(read_lines(line, socket).await)? {
        needs_secret = line
            .call::<Truth>("_mark_if_credentials_required", [&error])
            .await?
            .0;
        let is_closing = line.field::<Truth>("_closing").await?.0;
        if needs_secret && !is_closing {
            let why: String = own(line, "_credentials_missing_message")
                .call("", ())
                .await?;
            tracing::warn!("{why}");
        }
        if line.call::<Value>("_close_code_of", [&error]).await? == NOT_ALLOWED
            && line.field::<Truth>("_handshake_succeeded").await?.0
        {
            needs_new_proof = refused_later(line, &error, turn, is_closing).await?;
        } else if !is_closing && !needs_secret {
            tracing::warn!("relay ws read loop ended: {}", error.text());
        }
    }
    line.call::<Value>("_note_connection_ended", (socket, turn))
        .await?;
    // Only one task may call the connector at a time.
    let known: Tuple<(Truth, Truth, Truth)> =
        read(line, &["_closing", "_reconnect", "_auth_revoked"]).await?;
    let (is_closing, can_call, is_revoked) = known.items;
    let is_done = is_closing.0 || line.call::<Truth>("_dialer_running", ()).await?.0;
    if !is_done && !needs_secret {
        if needs_new_proof {
            let work = "_redial_with_fresh_token";
            let task = start(line, work, "relay-ws-auth-retry").await?;
            line.set("_auth_retry", task).await?;
        } else if can_call.0 && !is_revoked.0 {
            call_again(line).await?;
        }
    }
    if needs_secret {
        line.make("_credentials_missing", ()).await?;
    }
    Ok(())
}

/// Reads one line after the other. A line can come in more than one part.
async fn read_lines(line: &Live<'_>, socket: &Live<'_>) -> Step<()> {
    let parts = socket.part_of("__aiter__", ()).await?;
    let mut text = String::new();
    loop {
        let part: Value = match parts.call("__anext__", ()).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(()),
            part => part?,
        };
        match part {
            Value::String(part) => text += &part,
            part => {
                let part: String = line.function("builtins:str", (part, "utf-8")).await?;
                text += &part;
            }
        }
        while let Some((first, rest)) = text.split_once('\n') {
            let (first, rest) = (first.to_owned(), rest.to_owned());
            text = rest;
            if !strip(&first).is_empty() {
                Box::pin(take(line, &first)).await?;
            }
        }
    }
}

/// The connector did not take the proof of this gateway, but it did before. The proof can be too old, so one new call
/// with a new proof is good. The result is whether to make that call.
async fn refused_later(
    line: &Live<'_>,
    error: &HermesError,
    turn: i64,
    is_closing: bool,
) -> Step<bool> {
    if line.call::<Value>("_close_reason_of", [error]).await? == TOO_OLD {
        if !is_closing {
            tracing::warn!(
                "relay ws closed 4401 with reason 'expired' — upgrade token expired, not revoked; reconnecting normally"
            );
        }
        return Ok(false);
    }
    if line.field::<Option<i64>>("_auth_retry_generation").await? == Some(turn) {
        refuse(line).await?;
        if !is_closing {
            tracing::warn!(
                "relay ws closed 4401 (unauthorized) again on a re-dial with a freshly minted token — treating as a \
                 revoked relay credential (opt-out); not reconnecting"
            );
        }
        return Ok(false);
    }
    if !is_closing {
        line.set("_auth_retry_pending", true).await?;
        tracing::warn!(
            "relay ws closed 4401 (unauthorized) after a successful handshake — re-dialing once with a fresh upgrade \
             token before treating it as a revoked credential (the token may simply have expired)"
        );
    }
    Ok(!is_closing)
}

/// The connector does not want this gateway any more.
async fn refuse(line: &Live<'_>) -> Step<()> {
    line.set("_auth_revoked", true).await?;
    line.call("_wake_progress.set", ()).await
}

/// Starts the task that calls until the connector answers.
async fn call_again(line: &Live<'_>) -> Step<()> {
    let task = start(line, "_reconnect_loop", "relay-ws-reconnect").await?;
    line.set("_supervisor", task).await
}

/// The first of these fields that has the right type.
async fn first_of(
    error: &Live<'_>,
    places: [&str; 3],
    is_right: impl Fn(&Value) -> bool + Sync,
) -> Step<Option<Value>> {
    for place in places {
        let known = error.known_field::<Value>(place).await?;
        if let Some(known) = known.filter(|known| is_right(known)) {
            return Ok(Some(known));
        }
    }
    Ok(None)
}

async fn call_until_it_works(line: &Live<'_>) -> Step<()> {
    let mut nap: Option<f64> = None;
    if line.field::<Truth>("_dormant").await?.0 {
        nap = Some(line.field("_dormant_redial_s").await?);
    }
    loop {
        let known: Tuple<(Truth, Truth)> = read(line, &["_closing", "_dormant"]).await?;
        let (is_closing, is_asleep) = known.items;
        if is_closing.0 {
            return Ok(());
        }
        let delay = if let Some(delay) = nap.filter(|_| is_asleep.0) {
            let most: f64 = line.field("_reconnect_max_backoff_s").await?;
            nap = Some((delay * 2.0).min(most));
            delay
        } else {
            let delay: f64 = line.call("_redial.next_delay", ()).await?;
            let count: i64 = line.field("_redial.attempt").await?;
            tracing::info!("relay ws re-dialing in {delay:.1}s (attempt {count})");
            delay
        };
        line.call::<Value>("_redial_sleep", [delay]).await?;
        if line.field::<Truth>("_closing").await?.0 {
            return Ok(());
        }
        line.call::<Value>("_await_redial_hold", ()).await?;
        if line.field::<Truth>("_closing").await?.0 {
            return Ok(());
        }
        let Err(error) = except(line.call::<Value>("_dial_and_start", ()).await)? else {
            tracing::info!("relay ws reconnected");
            return Ok(());
        };
        // The gateway makes a new line when it has a secret.
        if is_a(
            line,
            &error,
            &["gateway.relay.transport:RelayCredentialsMissing"],
        )
        .await?
            || line
                .call::<Truth>("_latch_if_fresh_token_refused", [&error])
                .await?
                .0
        {
            return Ok(());
        }
        tracing::warn!("relay ws reconnect failed: {}", error.text());
    }
}

/// Does what one line of the connector says.
async fn take(line: &Live<'_>, text: &str) -> Step<()> {
    let frame = match parse(text) {
        Ok(frame) => frame,
        Err(NoValue::OnlyPython) => line.function("json:loads", [text]).await?,
        Err(NoValue::Broken) => {
            tracing::warn!("relay: skipping malformed frame");
            return Ok(());
        }
    };
    let Value::Object(frame) = frame else {
        return Err(no_method(&frame, "get"));
    };
    match frame
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "descriptor" => ready(line, &frame).await,
        "inbound" => message(line, &frame).await,
        "going_idle_ack" => may_sleep(line).await,
        "outbound_result" => answer(line, &frame).await,
        "interrupt_inbound" => stop(line, &frame).await,
        "passthrough_forward" => request(line, &frame).await,
        // The others go from the gateway to the connector.
        _ => Ok(()),
    }
}

fn no_method(value: &Value, method: &str) -> HermesError {
    let class = crate::gateway::python::class_name(value);
    let why = format!("'{class}' object has no attribute '{method}'");
    HermesError::new("builtins:AttributeError", why)
}

/// An object in a frame, or an empty one.
fn inside(frame: &Frame, key: &str) -> Step<Frame> {
    match frame.get(key) {
        None => Ok(Map::new()),
        Some(Value::Object(inside)) => Ok(inside.clone()),
        Some(other) => Err(no_method(other, "get")),
    }
}

/// The connector tells what one of its chat apps can do. After that, the app works.
async fn ready(line: &Live<'_>, frame: &Frame) -> Step<()> {
    let known = frame
        .get("descriptor")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let known: String = line.function("json:dumps", [known]).await?;
    let known = own(line, "CapabilityDescriptor")
        .part_of("from_json", [known])
        .await?;
    let platform: Value = known.field("platform").await?;
    let bot: Value = line.call("_bot_id_for", [&platform]).await?;
    let has = "_descriptors_by_platform.__contains__";
    let is_new = !bot.is_null() && !line.call::<bool>(has, [&platform]).await?;
    if is_true(&platform) {
        line.call::<Value>("_descriptors_by_platform.__setitem__", (&platform, &known))
            .await?;
    }
    if line.child("_descriptor").await?.is_none() {
        line.set("_descriptor", &known).await?;
    }
    line.set("_handshake_succeeded", true).await?;
    let turn: Value = line.field("_dial_generation").await?;
    line.call::<Value>("_redial.connection_up", [&turn]).await?;
    if is_new {
        line.call::<Value>("_served_platforms.add", [&platform])
            .await?;
        if line.child("_on_platform_ready").await?.is_some()
            && !line.field::<Truth>("_closing").await?.0
        {
            let told = line.call::<Value>("_on_platform_ready", [&platform]).await;
            if let Err(error) = except(told)? {
                let name = str_of(&platform);
                let text = format!("relay platform-ready handler failed for {name}");
                log_error(line, FILE, "error", &text, &error).await?;
            }
        }
    }
    if let Some(waiting) = line.child("_descriptor_ready").await?
        && !waiting.call::<bool>("done", ()).await?
    {
        waiting.call::<Value>("set_result", [&known]).await?;
    }
    let names = ["_wake_pending", "_dormant_generation"];
    let known: Tuple<(Truth, Value)> = read(line, &names).await?;
    let (is_waking, old) = known.items;
    if is_waking.0 && turn != old {
        line.set("_dormant", false).await?;
        let mut has_all = true;
        for (platform, _) in bots(line).await? {
            has_all = has_all && line.call::<bool>(has, [platform]).await?;
        }
        line.set("_wake_pending", !has_all).await?;
    }
    line.call("_wake_progress.set", ()).await
}

/// A message of a person. The connector sends it again when it gets no sign that this gateway has it.
async fn message(line: &Live<'_>, frame: &Frame) -> Step<()> {
    if line.child("_inbound").await?.is_none() {
        return Ok(());
    }
    let event = event(line, &inside(frame, "event")?).await?;
    let scope = line.other("gateway.session_ingress_context:relay_callback");
    let work = scope.within("", (line, &event), line.make("_inbound", [&event]));
    let work = match except(work.await)? {
        Ok(work) => work,
        Err(error) => return log_error(line, FILE, "error", NOT_TAKEN, &error).await,
    };
    let id = frame.get("bufferId").unwrap_or(&Value::Null);
    if let Some(work) = work {
        // Somebody else ends this work, because it can wait for an answer that only this reader brings.
        let known = json!({"self": line, "buffer_id": id});
        let taken = line.callback(TAKEN, known, &["done"]).await?;
        work.call::<Value>("add_done_callback", [taken]).await?;
    } else if is_true(id) {
        line.call::<Value>("_send_inbound_ack", [str_of(id)])
            .await?;
    }
    Ok(())
}

/// The connector keeps the messages now, so this gateway can sleep.
async fn may_sleep(line: &Live<'_>) -> Step<()> {
    if let Some(waiting) = line.child("_going_idle_ack").await?
        && !waiting.call::<bool>("done", ()).await?
    {
        waiting.call::<Value>("set_result", [Value::Null]).await?;
    }
    Ok(())
}

/// The connector did an order.
async fn answer(line: &Live<'_>, frame: &Frame) -> Step<()> {
    let id = frame.get("requestId").cloned().unwrap_or_else(|| json!(""));
    if let Some(waiting) = line.later("_pending.get", [id]).await?
        && !waiting.call::<bool>("done", ()).await?
    {
        let result = frame.get("result").cloned();
        let result = result.unwrap_or_else(|| json!({}));
        waiting.call::<Value>("set_result", [result]).await?;
    }
    Ok(())
}

/// A person wants the bot to stop.
async fn stop(line: &Live<'_>, frame: &Frame) -> Step<()> {
    if line.child("_interrupt_inbound_handler").await?.is_some() {
        let word = |key: &str| frame.get(key).cloned().unwrap_or_else(|| json!(""));
        let args = (word("session_key"), word("chat_id"));
        line.call::<Value>("_interrupt_inbound_handler", args)
            .await?;
    }
    Ok(())
}

/// A request of a chat app, for example a press of a button in Discord.
async fn request(line: &Live<'_>, frame: &Frame) -> Step<()> {
    if line.child("_passthrough_handler").await?.is_none() {
        return Ok(());
    }
    let request = passed_on(line, &inside(frame, "forward")?).await?;
    let id = frame.get("bufferId").unwrap_or(&Value::Null);
    let scope = line.other("gateway.session_ingress_context:relay_callback");
    let work = line.call::<Value>("_passthrough_handler", (&request, id));
    scope.within("", (line, &request), work).await?;
    Ok(())
}
