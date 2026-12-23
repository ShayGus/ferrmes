//! The way of a message that comes while the chat has a turn.

use serde_json::{Map, Value, json};

use super::{
    Step, fields,
    fifo::{Places, shown},
};
use crate::gateway::{
    delivery::objects::translated,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Member, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_reply_to",
        &[
            ".event.source.platform",
            ".event.source.thread_id",
            ".event.source.chat_type",
            ".event.internal",
            ".event.message_id",
        ],
        |call, reply_anchor: Value| {
            let app: Value = call.need(".event.source.platform")?;
            let thread: Value = call.need(".event.source.thread_id")?;
            if app.get("v") == Some(&json!("telegram")) && is_true(&thread) {
                let kind: Value = call.need(".event.source.chat_type")?;
                if kind == "dm" {
                    reply_anchor
                } else {
                    Value::Null
                }
            } else {
                // The id of a wake of Hermes is no message of the chat.
                let is_internal: Option<Value> = call.maybe(".event.internal").ok()?;
                if is_internal.is_some_and(|value| is_true(&value)) {
                    Value::Null
                } else {
                    call.need(".event.message_id")?
                }
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._send_busy_drain_notice",
        |call, session_key: Value, effective_mode: Value| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            let source = event.part("source").await?;
            let Some(adapter) = gateway.make("_delivery_adapter_for", [source]).await? else {
                return Ok(());
            };
            let mut text = "gateway.busy.drain_rejected";
            if gateway
                .says("_queue_during_drain_enabled", [effective_mode])
                .await?
            {
                gateway
                    .call::<Value>("_queue_or_replace_pending_event", (session_key, &event))
                    .await?;
                text = "gateway.busy.drain_queued";
            }
            let action: Value = gateway.call("_status_action_gerund", ()).await?;
            let text = translated(&gateway, text, json!({"action": action})).await?;
            gateway
                .call("_send_busy_reply", (event, adapter, text))
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_or_replace_pending_event",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            queue(&gateway, &session_key, &Live::argument(call, "event")).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._handle_active_session_busy_message",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            handle(&gateway, &session_key, &Live::argument(call, "event")).await
        }
    ),
];

/// The value of a message kind, such as `text`.
fn kind_of(kind: Option<&Value>) -> &str {
    let value = kind.and_then(|kind| kind.get("v"));
    value.and_then(Value::as_str).unwrap_or_default()
}

/// What decides whether two messages can become one: both come from the same source, with the same rights.
async fn rights(event: &Live<'_>, names: &[String]) -> Step<Vec<Value>> {
    let mut rights = Vec::new();
    for (name, default) in [
        ("internal", false),
        ("inherit_channel_pin", false),
        ("allow_gateway_control", true),
    ] {
        let value: Option<Value> = event.known_field(name).await?;
        rights.push(value.unwrap_or(json!(default)));
    }
    let notes = event.child("metadata").await?;
    let notes: Map<String, Value> = match notes {
        Some(notes) if notes.is_true().await? => notes.field("").await?,
        _ => Map::new(),
    };
    rights.extend(
        names
            .iter()
            .map(|name| notes.get(name).cloned().unwrap_or_default()),
    );
    Ok(rights)
}

/// Lets a message wait for the end of the turn. Each message gets a turn of its own, in the order in which they came.
/// Only photos that come one after the other are one message.
async fn queue(gateway: &Live<'_>, key: &Value, event: &Live<'_>) -> Step<()> {
    let source = event.part("source").await?;
    let Some(adapter) = gateway.make("_delivery_adapter_for", [source]).await? else {
        return Ok(());
    };
    let staged = match Places::real(Some(adapter.clone())).await? {
        Some(places) => places.get(key).await?.map(|staged| (places, staged)),
        None => None,
    };
    if let Some((places, staged)) = staged {
        let old: Option<Value> = staged.known_field("message_type").await?;
        let new: Option<Value> = event.known_field("message_type").await?;
        let (old, new) = (kind_of(old.as_ref()), kind_of(new.as_ref()));
        let is_album = [old, new].contains(&"photo")
            && [old, new]
                .iter()
                .all(|kind| ["text", "photo"].contains(kind));
        if is_album {
            let names: Tuple<Vec<String>> = gateway.field("_SECURITY_METADATA_KEYS").await?;
            if rights(&staged, &names.items).await? == rights(event, &names.items).await?
                && !staged.says("reply_context_conflicts", [event]).await?
            {
                gateway
                    .other("gateway.platforms.base:merge_pending_message_event")
                    .call_named::<Value>(
                        "",
                        (&places.0, key, event),
                        json!({"merge_text": new == "text"}),
                    )
                    .await?;
                return event.set("_gateway_accepted", true).await;
            }
        }
    }
    let named = json!({"adapter": adapter});
    let count: i64 = gateway.call_named("_queue_depth", [key], named).await?;
    let limit: i64 = gateway.field("_BUSY_QUEUE_MAX_PENDING").await?;
    if count >= limit {
        let key = shown(key);
        tracing::warn!(
            "Dropping busy-mode follow-up for session {key} — pending queue at cap ({limit})."
        );
        return Ok(());
    }
    gateway.call("_enqueue_fifo", (key, event, adapter)).await
}

/// Takes a message of a chat that has a turn. Returns `false` when the adapter must keep it for the next turn.
async fn handle(gateway: &Live<'_>, key: &Value, event: &Live<'_>) -> Step<bool> {
    let source = event.part("source").await?;
    let is_internal = event.is_on("internal").await?;
    let may_control: Value = event.field("allow_gateway_control").await?;
    if is_internal && is_true(&may_control) {
        // A wake of Hermes has no sender, so there is nothing to check. Its text stays apart from those of people.
        let adapter = gateway.make("_delivery_adapter_for", [&source]).await?;
        let Some(places) = Places::of(adapter).await? else {
            return Ok(false);
        };
        if !places.has(key).await? {
            return Ok(false);
        }
        gateway
            .call::<Value>("_queue_or_replace_pending_event", (key, event))
            .await?;
        return Ok(true);
    }
    if !is_welcome(gateway, key, event, &source).await? {
        return Ok(true);
    }
    if gateway.says("_mute_drops", [event]).await? {
        // A muted chat can still answer a question of the agent.
        gateway
            .call::<Value>("_route_plaintext_approval_while_busy", (event, key))
            .await?;
        return Ok(true);
    }
    let mode: Value = gateway
        .call("_effective_busy_input_mode", [&source])
        .await?;
    if is_true(&gateway.field("_draining").await?) {
        gateway
            .call::<Value>("_send_busy_drain_notice", (event, key, mode))
            .await?;
        return Ok(true);
    }
    if gateway
        .says("_route_plaintext_approval_while_busy", (event, key))
        .await?
    {
        return Ok(true);
    }
    let Some(adapter) = gateway.make("_delivery_adapter_for", [&source]).await? else {
        return Ok(false);
    };
    let command: Tuple<(Value, Value)> = gateway
        .call("_busy_command_turn", (event, key, &adapter))
        .await?;
    let (is_command, reply) = command.items;
    if is_true(&is_command) {
        if is_true(&reply) {
            gateway
                .call::<Value>("_send_busy_reply", (event, adapter, reply))
                .await?;
        }
        return Ok(true);
    }
    if is_internal {
        // The text of a plugin or of work in the background never interrupts the agent, and never goes into a turn.
        gateway
            .call::<Value>("_queue_or_replace_pending_event", (key, event))
            .await?;
        return Ok(true);
    }
    let kind: Member<Value> = event.field("message_type").await?;
    if kind.value == "text" {
        let text_mode: Value = gateway.call("_effective_busy_text_mode", [&source]).await?;
        if text_mode == "queue" && mode != "steer" {
            return Ok(false);
        }
    }
    let state = gateway.make("_peek_session_state", [key]).await?;
    let agent = match &state {
        Some(state) => state.child("turn.agent").await?,
        None => None,
    };
    let end = gateway
        .part_of(
            "_resolve_busy_steer_or_redirect",
            (event, key, mode, &agent),
        )
        .await?;
    // A text that is in the turn already must not come again as the next message.
    let is_in_the_turn: (Value, Value) = fields(&end, &["steered", "redirected"]).await?;
    if !is_true(&is_in_the_turn.0) && !is_true(&is_in_the_turn.1) {
        gateway
            .call::<Value>("_queue_or_replace_pending_event", (key, event))
            .await?;
    }
    gateway
        .call::<Value>(
            "_busy_interrupt_and_ack",
            (event, key, adapter, state, agent, end),
        )
        .await?;
    Ok(true)
}

/// Whether the sender may write into this chat. Nobody gets an answer to a message that is dropped here.
async fn is_welcome(
    gateway: &Live<'_>,
    key: &Value,
    event: &Live<'_>,
    source: &Live<'_>,
) -> Step<bool> {
    if !gateway.says("_authorize_source_prepared", [source]).await? {
        let user: Value = source.field("user_id").await?;
        let app = match source.child("platform").await? {
            Some(platform) => platform.field("value").await?,
            None => "unknown".into(),
        };
        let (user, app, key) = (shown(&user), shown(&app), shown(key));
        tracing::warn!(
            "Dropping message from unauthorized user in active session: user={user}, platform={app}, session={key}"
        );
        return Ok(false);
    }
    // Two bots that answer each other have a limit, also when their messages wait here.
    if !gateway
        .says("_admit_bot_message_for_source", [source])
        .await?
        || !gateway.says("_admit_bot_chain", [event]).await?
    {
        return Ok(false);
    }
    event.set("_bot_loop_admitted", true).await?;
    Ok(true)
}
