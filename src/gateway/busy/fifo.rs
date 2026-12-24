//! The messages that wait for the end of a turn, in their order. The adapter of the app has a place for the next one,
//! and a list of the gateway has the others.

use serde_json::{Value, json};

use super::{Step, carry};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::is_true,
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_during_drain_enabled",
        &["_restart_requested", "_busy_input_mode"],
        |call, busy_input_mode: Option<String>| {
            let is_restart: Value = call.need("_restart_requested")?;
            if is_true(&is_restart) {
                let mode = busy_input_mode.filter(|mode| !mode.is_empty());
                let mode = mode.or_else(|| call.need("_busy_input_mode"))?;
                json!(["queue", "steer"].contains(&mode.as_str()))
            } else {
                is_restart
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._overflow_queue",
        |call, session_key: Value| async { Queue::of(call, &session_key).others().await }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._enqueue_fifo",
        |call, session_key: Value| async {
            let event = Live::argument(call, "queued_event");
            let adapter = Live::optional(call, "adapter");
            Queue::of(call, &session_key).add(&event, adapter).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._promote_queued_event",
        |call, session_key: Value| async {
            let adapter = Live::optional(call, "adapter");
            let next = Live::optional(call, "pending_event");
            Queue::of(call, &session_key).promote(adapter, next).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._requeue_at_depth_cap",
        |call, session_key: Value, pending: Value| async {
            let source = Live::argument(call, "source");
            let event = Live::optional(call, "pending_event");
            Queue::of(call, &session_key)
                .put_back(&source, event, &pending)
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._followup_superseded",
        |call, session_key: Value, run_generation: Value, pending: Value| async {
            let source = Live::argument(call, "source");
            let event = Live::optional(call, "pending_event");
            Queue::of(call, &session_key)
                .is_too_late(&run_generation, &source, event, &pending)
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._requeue_event_at_front",
        |call, session_key: Value| async {
            let event = Live::argument(call, "event");
            let adapter = Live::optional(call, "adapter");
            Queue::of(call, &session_key)
                .put_first(&event, adapter)
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._take_wake_admitted_before_drain",
        |call, session_key: Value| async {
            let adapter = Live::optional(call, "adapter");
            Queue::of(call, &session_key).take_wake(adapter).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_depth",
        |call, session_key: Value| async {
            let adapter = Live::optional(call, "adapter");
            Queue::of(call, &session_key).length(adapter).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._rescue_orphaned_overflow",
        |call, session_key: Value| async {
            let adapter = Live::optional(call, "adapter");
            let rescued = Queue::of(call, &session_key).rescue(adapter).await;
            rescued.or_else(|error| {
                if error.is_cancel() {
                    return Err(error);
                }
                let key = shown(&session_key);
                tracing::debug!("FIFO overflow rescue failed for {key}: {error}");
                Ok(None)
            })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._is_goal_continuation_event",
        |call, event_or_text: Value| async {
            match event_or_text {
                Value::Null => Ok(false),
                Value::String(text) => Ok(starts_as_a_goal(&text)),
                _ => is_goal_turn(&Live::argument(call, "event_or_text")).await,
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._clear_goal_pending_continuations",
        |call, session_key: Value| async {
            let adapter = Live::optional(call, "adapter");
            Queue::of(call, &session_key).drop_goal_turns(adapter).await
        }
    ),
];

/// How a key or another value looks in a line of the log.
pub(super) use crate::gateway::delivery::objects::shown;

/// The waiting messages of one chat.
pub(super) struct Queue<'a, 'k> {
    pub(super) gateway: Live<'a>,
    pub(super) key: &'k Value,
}

impl<'a, 'k> Queue<'a, 'k> {
    pub(super) fn of(call: &'a crate::gateway::rules::Call, key: &'k Value) -> Self {
        Self::in_gateway(Live::argument(call, "self"), key)
    }

    pub(super) fn in_gateway(gateway: Live<'a>, key: &'k Value) -> Self {
        Self { gateway, key }
    }

    /// The state of the chat. A new chat gets one.
    pub(super) async fn state(&self) -> Step<Live<'a>> {
        self.gateway.part_of("_session_state", [self.key]).await
    }

    /// The state of the chat, if it has one.
    pub(super) async fn known_state(&self) -> Step<Option<Live<'a>>> {
        self.gateway.make("_peek_session_state", [self.key]).await
    }

    /// The list of the messages after the next one. `None` is a chat without a state.
    pub(super) async fn others(&self) -> Step<Option<Live<'a>>> {
        match self.known_state().await? {
            Some(state) => state.child("conversation.queued_events").await,
            None => Ok(None),
        }
    }

    /// The same list as `self._overflow_queue(key)` of Hermes gives it. A list without a message is `None`.
    async fn waiting(&self) -> Step<Option<Live<'a>>> {
        let others = self.gateway.make("_overflow_queue", [self.key]).await?;
        match others {
            Some(others) if others.length().await? > 0 => Ok(Some(others)),
            _ => Ok(None),
        }
    }

    /// Puts a message before the others.
    pub(super) async fn insert_first(&self, event: &Live<'_>) -> Step<()> {
        let state = self.state().await?;
        state
            .call("conversation.queued_events.insert", (0, event))
            .await
    }

    /// Adds a message at the end.
    async fn add(&self, event: &Live<'_>, adapter: Option<Live<'a>>) -> Step<()> {
        let Some(places) = Places::of(adapter).await? else {
            return Ok(());
        };
        if places.has(self.key).await? {
            let state = self.state().await?;
            state
                .call::<()>("conversation.queued_events.append", [event])
                .await?;
        } else {
            places.set(self.key, event).await?;
        }
        event.set("_gateway_accepted", true).await?;
        // A later /mute does not drop a message that is accepted.
        event.set("_mute_exempt", true).await
    }

    /// The next message after the place of the adapter became empty. With a `next` message, the first one of the list
    /// goes to that place.
    async fn promote(
        &self,
        adapter: Option<Live<'a>>,
        next: Option<Live<'a>>,
    ) -> Step<Option<Live<'a>>> {
        let Some(others) = self.waiting().await? else {
            return Ok(next);
        };
        if next.is_none() {
            return others.make("pop", [0]).await;
        }
        // Without an adapter the message stays in the list, and so it is not lost.
        if let Some(places) = Places::of(adapter).await? {
            let first = others.part_of("pop", [0]).await?;
            places.set(self.key, &first).await?;
        }
        Ok(next)
    }

    /// Gives a message back that the turn took and cannot run. It is the first one again.
    pub(super) async fn put_back(
        &self,
        source: &Live<'_>,
        event: Option<Live<'a>>,
        text: &Value,
    ) -> Step<()> {
        let adapter = self
            .gateway
            .make("_delivery_adapter_for", [source])
            .await?
            .filter(|_| is_true(self.key));
        let Some(adapter) = adapter else {
            return Ok(());
        };
        let event = match event {
            Some(event) => event,
            None if !is_true(text) => return Ok(()),
            // The text of a late /steer or of an interrupt has no message of its own.
            None => carry::event(&self.gateway, self.key, source, text).await?,
        };
        self.gateway
            .call("_requeue_event_at_front", (self.key, event, adapter))
            .await
    }

    /// Whether a /stop, a /new or a newer turn took the chat after this turn took its next message. Then the message
    /// goes back to the list, if it is a wake of Hermes, and else it ends with the chat that was stopped.
    async fn is_too_late(
        &self,
        run: &Value,
        source: &Live<'a>,
        event: Option<Live<'a>>,
        text: &Value,
    ) -> Step<bool> {
        let is_current = self
            .gateway
            .part_of("_run_still_current_fn", (self.key, run))
            .await?;
        if is_true(&is_current.call("", ()).await?) {
            return Ok(false);
        }
        let key = or_unknown(self.key);
        let is_wake = match &event {
            Some(event) => is_true(&event.field("internal").await?),
            None => false,
        };
        if is_wake {
            tracing::info!(
                "Handing a dequeued wake back to {key}: its turn was superseded before it started"
            );
            self.gateway
                .call::<()>("_requeue_at_depth_cap", (self.key, source, event, text))
                .await?;
        } else {
            tracing::info!("Discarding a follow-up dequeued by a superseded turn for {key}");
        }
        Ok(true)
    }

    /// Makes a message the first one. The one in the place of the adapter goes to the front of the list.
    async fn put_first(&self, event: &Live<'_>, adapter: Option<Live<'a>>) -> Step<()> {
        let Some(places) = Places::of(adapter).await? else {
            return Ok(());
        };
        if let Some(staged) = places.get(self.key).await? {
            self.insert_first(&staged).await?;
        }
        places.set(self.key, event).await
    }

    /// Takes the first wake that Hermes accepted before a restart began. Its sender does not send it again.
    async fn take_wake(&self, adapter: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
        let places = Places::of(adapter.clone()).await?;
        if let Some(places) = places
            && places.0.length().await? > 0
            && let Some(event) = places.get(self.key).await?
            && is_early(&event).await?
        {
            let event: Option<Live<'_>> = places.0.make("pop", [self.key]).await?;
            return self
                .gateway
                .make("_promote_queued_event", (self.key, adapter, event))
                .await;
        }
        let Some(others) = self.waiting().await? else {
            return Ok(None);
        };
        for index in 0..others.length().await? {
            if let Some(event) = others.item(index).await?
                && is_early(&event).await?
            {
                return others.make("pop", [index]).await;
            }
        }
        Ok(None)
    }

    async fn length(&self, adapter: Option<Live<'a>>) -> Step<usize> {
        let others = self.waiting().await?;
        let mut length = match others {
            Some(others) => others.length().await?,
            None => 0,
        };
        if let Some(places) = Places::of(adapter).await?
            && places.has(self.key).await?
        {
            length += 1;
        }
        Ok(length)
    }

    /// Takes the oldest message of a chat that has no turn: an earlier turn ended without taking it. The one after it
    /// goes to the place of the adapter, so that a new message waits behind it.
    async fn rescue(&self, adapter: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
        let Some(others) = self.waiting().await? else {
            return Ok(None);
        };
        let Some(places) = Places::real(adapter).await? else {
            return Ok(None);
        };
        if places.get(self.key).await?.is_some() {
            return Ok(None);
        }
        let first = others.make("pop", [0]).await?;
        let mut length = others.length().await?;
        if length > 0 {
            let second = others.part_of("pop", [0]).await?;
            places.set(self.key, &second).await?;
            length -= 1;
        }
        let key = shown(self.key);
        tracing::warn!(
            "Rescued orphaned FIFO overflow event for idle session {key} — it was queued during a busy window but the \
             post-turn drain never promoted it (#99882)"
        );
        if length > 0 {
            tracing::warn!(
                "{length} overflow event(s) still queued for session {key} after rescue staging (will drain via normal \
                 promotion)"
            );
        }
        Ok(first)
    }

    /// Drops the turns that `/goal` put into the queue. The messages of the person stay. Returns how many it dropped.
    async fn drop_goal_turns(&self, adapter: Option<Live<'a>>) -> Step<usize> {
        let mut count = 0;
        if let Some(places) = Places::real(adapter).await?
            && let Some(event) = places.get(self.key).await?
            && is_goal_turn(&event).await?
        {
            places.0.make("pop", (self.key, Value::Null)).await?;
            count += 1;
        }
        if let Some(others) = self.waiting().await? {
            let mut kept = Vec::new();
            let length = others.length().await?;
            for index in 0..length {
                if let Some(event) = others.item(index).await?
                    && !is_goal_turn(&event).await?
                {
                    kept.push(event);
                }
            }
            count += length - kept.len();
            if let Some(state) = self.known_state().await? {
                let conversation = state.part("conversation").await?;
                conversation.set("queued_events", kept).await?;
            }
        }
        Ok(count)
    }
}

async fn is_goal_turn(event: &Live<'_>) -> Step<bool> {
    if event.is_on("_goal_round").await? {
        return Ok(true);
    }
    let text: Option<Value> = event.known_field("text").await?;
    Ok(text.is_some_and(|text| starts_as_a_goal(&shown(&text))))
}

/// The start of the text that `/goal` gives to the agent for the next step.
fn starts_as_a_goal(text: &str) -> bool {
    text.starts_with("[Continuing toward your standing goal]\nGoal:")
}

async fn is_early(event: &Live<'_>) -> Step<bool> {
    let is_early: Option<Value> = event.known_field("_admitted_before_drain").await?;
    Ok(is_early == Some(Value::Bool(true)))
}

/// The key of a chat, or a question mark.
pub(super) fn or_unknown(key: &Value) -> String {
    if is_true(key) {
        shown(key)
    } else {
        "?".to_owned()
    }
}

/// The next message of each chat, in the adapter of an app.
pub(super) struct Places<'a>(pub(super) Live<'a>);

impl<'a> Places<'a> {
    /// `None` is an adapter that has no such places.
    pub(super) async fn of(adapter: Option<Live<'a>>) -> Step<Option<Self>> {
        Ok(match adapter {
            Some(adapter) => adapter.child("_pending_messages").await?.map(Self),
            None => None,
        })
    }

    /// The same, but only for a dictionary.
    pub(super) async fn real(adapter: Option<Live<'a>>) -> Step<Option<Self>> {
        if let Some(places) = Self::of(adapter).await?
            && places.0.is_one_of(&["builtins:dict"]).await?
        {
            return Ok(Some(places));
        }
        Ok(None)
    }

    pub(super) async fn has(&self, key: &Value) -> Step<bool> {
        self.0.call("__contains__", [key]).await
    }

    pub(super) async fn get(&self, key: &Value) -> Step<Option<Live<'a>>> {
        self.0.make("get", [key]).await
    }

    pub(super) async fn set(&self, key: &Value, event: &Live<'_>) -> Step<()> {
        self.0.put("", key, event).await
    }
}

/// The text of `(value or "").strip()`.
pub(super) fn stripped(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_default(|value| strip(&shown(value)).to_owned())
}
