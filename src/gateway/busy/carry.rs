//! What a turn leaves over for the next one: a text of `/steer` that came too late, and a message that must wait until a
//! failed turn is settled.

use serde_json::{Value, json};

use super::{
    Step,
    fifo::{Places, Queue, or_unknown, shown, stripped},
};
use crate::gateway::{
    delivery::caught,
    python::{first_letters, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._carry_over_event",
        |call, session_key: Value, text: Value| async {
            let gateway = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            event(&gateway, &session_key, &source, &text).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._defer_past_failed_settlement",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let result = Live::argument(call, "result");
            let is_exhausted: Value = result.call("get", ["compression_exhausted"]).await?;
            if !is_true(&is_exhausted) {
                let reason: Value = result.call("get", ["failure_reason"]).await?;
                if reason != "content_policy_blocked" {
                    return Ok(json!(false));
                }
            }
            let [adapter, source, event] =
                ["adapter", "source", "pending_event"].map(|name| Live::argument(call, name));
            let args = (result, adapter, source, session_key, event);
            gateway.call("_defer_past_exhaustion_reset", args).await
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._defer_past_exhaustion_reset",
        |call, session_key: Value| async {
            let left = Left {
                queue: Queue::of(call, &session_key),
                result: Live::argument(call, "result"),
                source: Live::argument(call, "source"),
            };
            let event = Live::optional(call, "pending_event");
            left.wait_for_the_end(&Live::argument(call, "adapter"), event)
                .await
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._adapter_drains_after_turn",
        |call, session_key: Value| async {
            let queue = Queue::of(call, &session_key);
            if !is_admission(&queue.gateway).await? {
                return Ok(true);
            }
            let state = queue.state().await?;
            Ok(match state.child("turn.event").await? {
                Some(event) => is_drained_later(&event).await?,
                None => false,
            })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._take_steer_before_eviction",
        |call, session_key: Value| async {
            let source = Live::optional(call, "source");
            let event = Live::optional(call, "event");
            take_steer(&Queue::of(call, &session_key), source, event).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._return_steer_on_receipt",
        |call, session_key: Value, text: String, newly_drained: bool| async {
            let gateway = Live::argument(call, "self");
            return_steer(&gateway, &session_key, &text, newly_drained).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_steer_after_eviction",
        |call, session_key: Value, steer: Value| async {
            if !is_true(&steer) {
                return Ok(());
            }
            let gateway = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let adapter = gateway.make("_delivery_adapter_for", [&source]).await?;
            let next = gateway
                .make("_carry_over_event", (&session_key, &source, &steer))
                .await?;
            gateway
                .call::<()>("_requeue_event_at_front", (&session_key, next, adapter))
                .await?;
            let key = shown(&session_key);
            tracing::info!(
                "Queued a /steer left on the evicted agent of session {key} as its next turn"
            );
            Ok(())
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._discard_pending_command",
        |call, pending: Value| async {
            let result = Live::optional(call, "result");
            let event = Live::optional(call, "pending_event");
            if is_command(call, result, event.as_ref(), &pending).await? {
                return Ok(Tuple {
                    items: (None, Value::Null),
                });
            }
            Ok(Tuple {
                items: (event, pending),
            })
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._merge_leftover_steer",
        |call, session_key: Value, pending: Value| async {
            let left = Left {
                queue: Queue::of(call, &session_key),
                result: Live::argument(call, "result"),
                source: Live::argument(call, "source"),
            };
            let adapter = Live::optional(call, "adapter");
            let event = Live::optional(call, "pending_event");
            let text = match Live::optional(call, "result") {
                Some(result) if result.is_true().await? => left.steer().await?,
                _ => String::new(),
            };
            if text.is_empty() {
                return Ok(Tuple {
                    items: (event, pending),
                });
            }
            let items = left.merge(&text, adapter, event, pending).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._follow_up_turn_scope",
        |call, session_key: Value, pending: Value, private: Option<bool>| async {
            let queue = Queue::of(call, &session_key);
            let event = if let Some(event) = Live::optional(call, "pending_event") {
                event
            } else {
                let source = Live::argument(call, "source");
                let args = (&session_key, source, &pending);
                queue.gateway.part_of("_carry_over_event", args).await?
            };
            if let Some(is_private) = private {
                event.set("_reply_private", is_private).await?;
            }
            let turn = queue.state().await?.part("turn").await?;
            event
                .made_by("gateway.session_context:scoped_turn_actor", (&event, turn))
                .await
        }
    ),
];

/// A message for a text that the running turn left over. It has the sender of that turn, and the place of the chat as
/// the turn saw it. The text is never a command, also when it looks like one.
pub(super) async fn event<'a>(
    gateway: &Live<'a>,
    key: &Value,
    source: &Live<'_>,
    text: &Value,
) -> Step<Live<'a>> {
    let named = json!({"internal": true});
    let place = gateway
        .part_of_named("_pinned_channel_inputs", (key, Value::Null, source), named)
        .await?;
    let prompt: Value = place.value(0).await?;
    let source = place.item(1).await?;
    let state = gateway.part_of("_session_state", [key]).await?;
    let running = state.make("turn.running_event", ()).await?;
    let sender = match running {
        Some(running) => {
            let has_a_sender = running.known_field::<Value>("user_id").await?.is_some();
            if has_a_sender {
                Some(running)
            } else {
                running.child("source").await?
            }
        }
        None => None,
    };
    let (mut id, mut name) = (None, None);
    if let Some(sender) = sender {
        id = sender.known_field::<Value>("user_id").await?;
        name = sender.known_field::<Value>("user_name").await?;
    }
    let content = json!({
        "text": text, "source": source, "channel_prompt": prompt, "allow_gateway_control": false,
        "user_id": id, "user_name": name,
    });
    gateway
        .other("gateway.platforms.event:MessageEvent")
        .part_of_named("", (), content)
        .await
}

/// Whether the turn works on an entry of the queue in the database.
pub(super) async fn is_admission(any: &Live<'_>) -> Step<bool> {
    let entry: Value = any
        .function("gateway.session_ingress:executing_admission.get", ())
        .await?;
    Ok(is_true(&entry))
}

/// Whether the adapter takes the next message after the turn of this event.
async fn is_drained_later(event: &Live<'_>) -> Step<bool> {
    let value: Option<Value> = event.known_field("_adapter_drains_after").await?;
    Ok(value == Some(Value::Bool(true)))
}

/// What a turn left over.
struct Left<'a, 'k> {
    queue: Queue<'a, 'k>,
    result: Live<'a>,
    source: Live<'a>,
}

impl<'a> Left<'a, '_> {
    /// The text of a `/steer` that came after the last tool of the turn.
    async fn steer(&self) -> Step<String> {
        let text: Value = self.result.call("get", ["pending_steer"]).await?;
        Ok(stripped(Some(&text)))
    }

    async fn next_with(&self, text: &str) -> Step<Live<'a>> {
        let args = (self.queue.key, &self.source, text);
        self.queue.gateway.part_of("_carry_over_event", args).await
    }

    /// Leaves the next message for the new chat, because the old one is full or loses its last turn. Returns whether
    /// there was something to leave.
    async fn wait_for_the_end(
        &self,
        adapter: &Live<'a>,
        mut event: Option<Live<'a>>,
    ) -> Step<bool> {
        let Queue { gateway, key } = &self.queue;
        let steer = self.steer().await?;
        if event.is_none() && steer.is_empty() {
            return Ok(false);
        }
        if event.is_none() {
            let is_drained: Value = gateway.call("_adapter_drains_after_turn", [key]).await?;
            if !is_true(&is_drained) {
                // Nobody takes a message after this turn, so its sender gets the text back.
                gateway
                    .call::<()>("_return_steer_on_receipt", (key, steer))
                    .await?;
                return Ok(true);
            }
        }
        if !steer.is_empty() {
            if let Some(event) = event {
                self.queue.insert_first(&event).await?;
            }
            event = Some(self.next_with(&steer).await?);
        }
        adapter.put("_pending_messages", key, event).await?;
        let key = shown(key);
        tracing::info!(
            "Deferring queued follow-up for session {key} until after its compression-exhausted reset"
        );
        Ok(true)
    }

    /// Puts the text of the `/steer` before the message that waits, or after a text that waits. Returns the next
    /// message and the next text.
    async fn merge(
        &self,
        steer: &str,
        adapter: Option<Live<'a>>,
        event: Option<Live<'a>>,
        pending: Value,
    ) -> Step<(Option<Live<'a>>, Value)> {
        let Queue { gateway, key } = &self.queue;
        let start = first_letters(steer, 40);
        match event {
            None if !is_true(&pending) => {
                tracing::debug!("Delivering leftover /steer as next turn: '{start}...'");
                Ok((None, steer.into()))
            }
            None => {
                if is_true(key) {
                    let next = self.next_with(steer).await?;
                    gateway
                        .call::<()>("_enqueue_fifo", (key, next, adapter))
                        .await?;
                }
                let key = or_unknown(key);
                tracing::debug!(
                    "Enqueued leftover /steer behind pending message for session {key}: '{start}...'"
                );
                Ok((None, pending))
            }
            Some(event) => {
                let Some(adapter) = adapter.filter(|_| is_true(key)) else {
                    return Ok((Some(event), pending));
                };
                // The person wrote the text during the turn, so it comes before the message that waits.
                if let Some(places) = Places::real(Some(adapter)).await? {
                    if let Some(staged) = places.get(key).await? {
                        self.queue.insert_first(&staged).await?;
                    }
                    places.set(key, &event).await?;
                } else {
                    self.queue.insert_first(&event).await?;
                }
                let key = shown(key);
                tracing::debug!(
                    "Delivering leftover /steer before queued event for session {key}: '{start}...'"
                );
                Ok((None, steer.into()))
            }
        }
    }
}

/// Takes the text of a `/steer` from an agent that goes out of the cache, because its turn failed. Returns the text for
/// the next turn. When nobody takes a next turn, the text goes back to its sender.
async fn take_steer<'a>(
    queue: &Queue<'a, '_>,
    source: Option<Live<'a>>,
    event: Option<Live<'a>>,
) -> Step<Option<String>> {
    let Queue { gateway, key } = queue;
    let adapter = match source {
        Some(source) => gateway.make("_delivery_adapter_for", [source]).await?,
        None => None,
    };
    let has_places = Places::real(adapter).await?.is_some();
    let is_admission = is_admission(gateway).await?;
    let is_drained = has_places
        && (!is_admission
            || match &event {
                Some(event) => event.is_on("_adapter_drains_after").await?,
                None => false,
            });
    let has_a_way = is_drained || is_admission && receipt(gateway).await?.is_some();
    if !has_a_way {
        return Ok(None);
    }
    let lock = gateway.child("_agent_cache_lock").await?;
    let agent = async {
        let Some(cache) = gateway.child("_agent_cache").await? else {
            return Ok(None);
        };
        let entry = cache.make("get", [key]).await?;
        gateway
            .made_by("gateway.run_agent_cache:_first_agent", [entry])
            .await
    };
    let agent = match &lock {
        Some(lock) => lock.hold("", agent).await?,
        None => agent.await?,
    };
    let text = match agent {
        Some(agent) => {
            let take = match agent.method("_drain_leftover_steer").await? {
                Some(take) => Some(take),
                None => agent.method("_drain_pending_steer").await?,
            };
            match take {
                Some(take) => take.call::<Value>("", ()).await?,
                None => Value::Null,
            }
        }
        None => Value::Null,
    };
    let text = text.as_str().map(strip).filter(|text| !text.is_empty());
    let Some(text) = text else { return Ok(None) };
    if is_drained {
        return Ok(Some(text.to_owned()));
    }
    let named = json!({"newly_drained": true});
    gateway
        .call_named::<()>("_return_steer_on_receipt", (key, text), named)
        .await?;
    Ok(None)
}

/// The result of the turn that its sender gets, when the turn keeps one.
async fn receipt<'a>(any: &Live<'a>) -> Step<Option<Live<'a>>> {
    let kept = any
        .made_by("gateway.session_results:execution_result.get", ())
        .await?;
    let Some(kept) = kept else { return Ok(None) };
    if !kept.is_one_of(&["builtins:dict"]).await? {
        return Ok(None);
    }
    let Some(result) = kept.make("get", ["result"]).await? else {
        return Ok(None);
    };
    let is_dict = result.is_one_of(&["builtins:dict"]).await?;
    Ok(is_dict.then_some(result))
}

/// Gives the text back to its sender in the result of the turn. A text that is there already comes only once, but a
/// new one always comes, also when it is the same.
async fn return_steer(gateway: &Live<'_>, key: &Value, text: &str, is_new: bool) -> Step<()> {
    let Some(result) = receipt(gateway).await? else {
        return Ok(());
    };
    let before: Value = result.call("get", ["pending_steer"]).await?;
    let before = stripped(Some(&before));
    if !is_new && format!("\n{before}\n").contains(&format!("\n{text}\n")) {
        return Ok(());
    }
    let all = if before.is_empty() {
        text.to_owned()
    } else {
        format!("{before}\n{text}")
    };
    result.put("", "pending_steer", all).await?;
    let key = shown(key);
    tracing::info!("Returned a /steer of session {key} on its turn result");
    Ok(())
}

/// Whether the waiting text is a command. The agent never gets a command as the text of a person.
async fn is_command(
    call: &crate::gateway::rules::Call,
    result: Option<Live<'_>>,
    event: Option<&Live<'_>>,
    text: &Value,
) -> Step<bool> {
    let Some(text) = text.as_str() else {
        return Ok(false);
    };
    let clean = strip(text);
    if !clean.starts_with('/') {
        return Ok(false);
    }
    if let Some(event) = event {
        let may_control: Value = event.field("allow_gateway_control").await?;
        if !is_true(&may_control) {
            return Ok(false);
        }
    } else {
        let steer: Value = match result {
            Some(result) if result.is_true().await? => {
                result.call("get", ["pending_steer"]).await?
            }
            _ => Value::Null,
        };
        let steer = stripped(Some(&steer));
        if !steer.is_empty() && text == steer {
            return Ok(false);
        }
    }
    let word = clean.split(crate::gateway::python::is_space).next();
    let word = word.unwrap_or_default()[1..].to_lowercase();
    if word.is_empty() {
        return Ok(false);
    }
    let find = Live::name(call, "hermes_cli.commands:resolve_command");
    let Ok(Some(_)) = caught(find.make("", [&word]).await)? else {
        return Ok(false);
    };
    tracing::info!(
        "Discarding command '/{word}' from pending queue — commands must not be passed as agent input"
    );
    Ok(true)
}
