//! Messages that Telegram counts as read, but that cannot go to a chat now.
//!
//! Telegram does not send such a message again. So the adapter holds it until the connection is there, or gives it to
//! the adapter that takes its place. The same file has the stop of the way in before a new start of Hermes.

use serde_json::{Value, json};

use super::{
    Done,
    adapter::Adapter,
    batches::read,
    errors::Problem,
    polling::{IS_STOPPING, NEWS, ROUND, TAKES_NEWS},
    received::change,
    recovery::HEARTBEAT,
    stop::{BATCH_TASKS, BATCHES, HELD, HELD_TASK},
    tasks::{is_running, is_this_task, start, with_limit},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::caught,
    python::whole_number,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Object, Truth, is_true},
    },
};

/// The place of an event in the order in which Telegram sent them.
const PLACE: &str = "_telegram_arrival_seq";
const MODULE: &str = "plugins.platforms.telegram.telegram_held_inbound";
/// The adapter that took the place of this one.
const NEXT: &str = "_held_inbound_successor";
const MOST: &str = "HELD_INBOUND_MAX";
/// The seconds until the messages that came before a new start must be with their chats.
const SETTLE_LIMIT: i64 = 30;

/// `len(event.text or "")` for the log. The text itself never goes there.
async fn size_of(event: &Live<'_>) -> Done<usize> {
    let [text] = read(event, ["text"]).await?;
    Ok(match &text {
        Value::String(text) => text.chars().count(),
        Value::Object(halves) => halves
            .values()
            .next()
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
        _ => 0,
    })
}

/// The things of a list of Python, also when the list changes later.
async fn all_in<'a>(list: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let mut all = Vec::new();
    let list = list.other("builtins:list").part_of("", [list]).await?;
    for number in 0..list.length().await? {
        all.extend(list.item(number).await?);
    }
    Ok(all)
}

fn broken(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

impl<'a> Adapter<'a> {
    async fn drops(&self) -> Done<bool> {
        self.it
            .call::<Truth>("_should_drop_delayed_delivery", ())
            .await
            .map(|drops| drops.0)
    }

    /// Whether no connection comes back, so that nothing can wait for it.
    async fn is_final(&self) -> Done<bool> {
        self.it
            .call::<Truth>("_is_permanent_fatal", ())
            .await
            .map(|is_it| is_it.0)
    }

    async fn is_same_app(&self, app: &Live<'a>) -> Done<bool> {
        match self.it.child("_app").await? {
            Some(now) => now.same(app).await,
            None => Ok(false),
        }
    }

    async fn has(&self, field: &str) -> Done<bool> {
        Ok(self
            .it
            .known_field::<Truth>(field)
            .await?
            .is_some_and(|value| value.0))
    }

    /// Stops the calls for messages while the rest of Hermes still takes them. Telegram keeps the messages that nobody
    /// asked for.
    async fn stop_way_in(&self) -> Done<()> {
        if self
            .states([IS_STOPPING, "_webhook_mode"])
            .await?
            .contains(&true)
        {
            return Ok(());
        }
        self.close_way_in().await?;
        if self.has("_app.updater.running").await? {
            let stop = self.it.later("_app.updater.stop", ()).await?;
            with_limit(
                &self.it,
                stop,
                "_UPDATER_STOP_TIMEOUT",
                json!({"label": "stop_inbound"}),
            )
            .await?;
        }
        Ok(())
    }

    async fn restart_watch(&self) -> Done<()> {
        let watch = self.it.later("_polling_heartbeat_loop", ()).await?;
        self.it.call("_restart_task_attr", (HEARTBEAT, watch)).await
    }

    async fn recover_from_barrier(&self, app: &Live<'a>, reason: &str) -> Done<()> {
        self.it
            .call("_recover_after_restart_barrier_failure", (app, reason))
            .await
    }

    /// Stops the way in before a new start of Hermes, and waits for the messages that came before. `false` means that
    /// this is not the time for it.
    async fn settle(&self) -> Done<bool> {
        const NOT_CONFIRMED: &str = "updater stop was not confirmed";
        let near = &self.it;
        if near.field::<Truth>("_webhook_mode").await?.0 {
            return Ok(true);
        }
        let Some(app) = near.child("_app").await? else {
            return Ok(false);
        };
        let is_lost = self
            .states([IS_STOPPING, "has_fatal_error"])
            .await?
            .contains(&true)
            || near.call::<Truth>("_recovery_in_flight", ()).await?.0
            || !self.has("_app.running").await?
            || !self.has("_app.updater.running").await?;
        if is_lost {
            return Ok(false);
        }
        let [round, news, takes_news] = read(near, [ROUND, NEWS, TAKES_NEWS]).await?;
        if let Err(error) = near.call::<()>("stop_inbound", ()).await {
            let is_late = error.is_cancel()
                || crate::gateway::access::ask::is_a(near, &error, &["builtins:TimeoutError"])
                    .await?;
            let still_runs = !is_late
                && self.is_same_app(&app).await?
                && app
                    .known_field::<Truth>("updater.running")
                    .await?
                    .is_some_and(|is_on| is_on.0)
                && !self.drops().await?;
            if still_runs {
                // The library did not stop, so the old round goes on.
                let state = [
                    (ROUND, round),
                    (NEWS, news),
                    (TAKES_NEWS, takes_news),
                    ("_polling_teardown_started", false.into()),
                ];
                change(near, state).await?;
                self.restart_watch().await?;
            } else {
                self.recover_from_barrier(&app, NOT_CONFIRMED).await?;
            }
            return Err(error);
        }
        let work = async {
            let is_on = async |field: &str| {
                Ok::<_, HermesError>(
                    app.known_field::<Truth>(field)
                        .await?
                        .is_some_and(|is_on| is_on.0),
                )
            };
            if is_on("updater.running").await? {
                return Err(broken("Telegram updater did not stop"));
            }
            let wait = async {
                app.call::<()>("settle_fetched_updates", ()).await?;
                near.call::<()>("_settle_delayed_inbound", ()).await
            };
            near.other("asyncio:timeout")
                .within("", [SETTLE_LIMIT], wait)
                .await?;
            if !self.is_same_app(&app).await? || self.drops().await? || !is_on("running").await? {
                return Err(broken("Telegram adapter changed during restart settlement"));
            }
            Ok(())
        };
        if let Err(error) = work.await {
            near.call::<()>("resume_inbound_after_restart", ()).await?;
            return Err(error);
        }
        Ok(true)
    }

    /// Opens the way in again when the new start of Hermes does not come now.
    async fn resume(&self) -> Done<()> {
        let near = &self.it;
        let Some(app) = near.child("_app").await? else {
            return Ok(());
        };
        let [has_webhook, is_dead] = self.states(["_webhook_mode", "has_fatal_error"]).await?;
        if has_webhook || is_dead || self.drops().await? {
            return Ok(());
        }
        near.set("_polling_teardown_started", false).await?;
        self.restart_watch().await?;
        let work = async {
            if !app.field::<Truth>("updater.running").await?.0 {
                let on_error = near.child("_polling_error_callback_ref").await?;
                let named = json!({"drop_pending_updates": false, "error_callback": on_error});
                near.part_of_named("_start_polling_once", [&app], named)
                    .await?;
            }
            Ok(())
        };
        if let Err(error) = caught(work.await)? {
            if !self.is_ending().await? {
                self.recover_from_barrier(&app, "polling could not resume")
                    .await?;
            }
            return Err(error);
        }
        Ok(())
    }

    /// Waits until no batch and no task holds a message.
    async fn settle_batches(&self) -> Done<()> {
        let near = &self.it;
        near.call::<()>("_schedule_held_inbound_redispatch", ())
            .await?;
        loop {
            let mut tasks = Vec::new();
            for field in BATCH_TASKS.into_iter().chain(["_committed_flush_tasks"]) {
                tasks.extend(all_in(&near.part_of(&format!("{field}.values"), ()).await?).await?);
            }
            tasks.extend(near.child(HELD_TASK).await?);
            let mut working = Vec::new();
            for task in tasks {
                if is_running(Some(&task)).await? {
                    working.push(task);
                }
            }
            if working.is_empty() {
                break;
            }
            near.function::<()>("asyncio:wait", [&working]).await?;
            for task in &working {
                if is_running(Some(task)).await? {
                    continue;
                }
                if task.call::<bool>("cancelled", ()).await? {
                    let text = "Telegram delayed inbound dispatch was cancelled during settlement";
                    return Err(broken(text));
                }
                task.call::<()>("result", ()).await?;
            }
        }
        if self.has("_pending_text_batches").await?
            || near.call::<Truth>("holds_unadmitted_input", ()).await?.0
        {
            return Err(broken(
                "Telegram still holds unadmitted input after settlement",
            ));
        }
        Ok(())
    }

    /// Starts the task that gives the held messages to their chats. One such task is enough.
    async fn send_held_later(&self) -> Done<()> {
        let near = &self.it;
        if self.is_final().await? || self.drops().await? || !self.has(HELD).await? {
            return Ok(());
        }
        if let Err(error) = near.other("asyncio:get_running_loop").part_of("", ()).await {
            return if error.is("builtins:RuntimeError") {
                Ok(())
            } else {
                Err(error)
            };
        }
        let mut before = near.child(HELD_TASK).await?;
        if is_this_task(near, HELD_TASK).await? {
            before = None;
        } else if is_running(before.as_ref()).await? {
            return Ok(());
        }
        let work = near
            .later_named("_redispatch_held_inbound", (), json!({"prior": before}))
            .await?;
        near.set(HELD_TASK, start(near, work).await?).await
    }

    /// Holds one event. An event that is held twice counts once.
    async fn hold_event(&self, event: &Live<'a>, place: &str, starts: bool) -> Done<()> {
        let near = &self.it;
        if self.is_final().await? {
            let size = size_of(event).await?;
            tracing::warn!(
                "[Telegram] Discarding inbound under non-retryable fatal ({place}, {size} chars)"
            );
            return Ok(());
        }
        if let Some(next) = near.child(NEXT).await?
            && let Some(next) = next.make("", ()).await?
        {
            // The update that is in work belongs to this adapter and not to the next one.
            near.call::<()>("_accept_update", ()).await?;
            let named = json!({"where": format!("{place}-forwarded"), "schedule": starts});
            return next.call_named("_adopt_held_event", [event], named).await;
        }
        let held = if let Some(held) = near.child(HELD).await? {
            held
        } else {
            let held = near.other("builtins:list").part_of("", ()).await?;
            near.set(HELD, &held).await?;
            held
        };
        let is_it = json!({(NEW.as_str()): "functools:partial", "args": [Object::name("operator:is_"), event], "named": {}});
        let is_it = json!({(NEW.as_str()): "builtins:map", "args": [is_it, held], "named": {}});
        if near.function::<bool>("builtins:any", [is_it]).await? {
            return Ok(());
        }
        let most = self.setting::<Value>(MOST).filter(is_true);
        let most = most
            .as_ref()
            .and_then(whole_number)
            .and_then(|most| usize::try_from(most).ok())
            .unwrap_or(64);
        while held.length().await? >= most {
            let oldest = held.part_of("pop", [0]).await?;
            let size = size_of(&oldest).await?;
            tracing::warn!(
                "[Telegram] Held-inbound queue full ({most}); dropping oldest ({size} chars)"
            );
        }
        near.function::<()>(&format!("{MODULE}:_insert_by_arrival"), (&held, event))
            .await?;
        near.call::<()>("_accept_update", ()).await?;
        let (size, count, drops) = (
            size_of(event).await?,
            held.length().await?,
            self.drops().await?,
        );
        let next = match (drops, starts) {
            (true, _) => " - will redispatch on reconnect",
            (false, true) => " - scheduling redispatch",
            (false, false) => "",
        };
        tracing::warn!("[Telegram] Holding inbound ({place}, {size} chars, queue={count}){next}");
        // With a connection, no later event would start this.
        if starts && !drops {
            near.call::<()>("_schedule_held_inbound_redispatch", ())
                .await?;
        }
        Ok(())
    }

    /// Takes the held events of the adapter that this one replaces.
    async fn adopt(&self, old: &Live<'a>) -> Done<()> {
        let near = &self.it;
        // This adapter holds its events itself now. A link back would send them in a circle.
        near.set(NEXT, None::<()>).await?;
        if old
            .call::<Truth>("_should_drop_delayed_delivery", ())
            .await?
            .0
        {
            // These events are older than each event of this adapter, so they come first.
            old.call::<()>("_salvage_buffered_inbound", ()).await?;
        }
        let link = near.other("weakref:ref").part_of("", [near]).await?;
        old.set(NEXT, link).await?;
        if let Some(held) = old.child(HELD).await? {
            let events = all_in(&held).await?;
            held.call::<()>("clear", ()).await?;
            for event in events {
                let named = json!({"where": "adopted", "schedule": false});
                near.call_named::<()>("_adopt_held_event", [event], named)
                    .await?;
            }
        }
        near.call("_schedule_held_inbound_redispatch", ()).await
    }

    async fn hold_again(&self, events: &[Live<'a>], place: &str) -> Done<()> {
        self.it.call("_rehold_from", (events, 0, place)).await
    }

    /// Gives the held events to their chats, in their order.
    async fn send_held(&self, before: Option<Live<'a>>) -> Done<()> {
        let near = &self.it;
        let this = near.other("asyncio:current_task").later("", ()).await?;
        let is_this = match (&before, &this) {
            (Some(before), Some(this)) => before.same(this).await?,
            (None, None) => true,
            _ => false,
        };
        if !is_this {
            near.function::<()>(&format!("{MODULE}:cancel_task"), [before])
                .await?;
        }
        let held = near.child(HELD).await?;
        let events = match &held {
            Some(held) => all_in(held).await?,
            None => Vec::new(),
        };
        let clear = async || match &held {
            Some(held) => held.call::<()>("clear", ()).await,
            None => Ok(()),
        };
        let count = events.len();
        if self.is_final().await? {
            if count > 0 {
                clear().await?;
                tracing::warn!(
                    "[Telegram] Redispatch aborted; discarded {count} held inbound under non-retryable fatal"
                );
            }
            return Ok(());
        }
        if count == 0 {
            return Ok(());
        }
        // Events that come from now on go into the empty list, for the next run.
        clear().await?;
        tracing::warn!("[Telegram] Redispatching {count} held inbound message(s)");
        let result = self.send_in_order(&events).await;
        let may_follow = !matches!(result, Ok(false));
        if may_follow && self.has(HELD).await? && !self.drops().await? && !self.is_final().await? {
            near.call::<()>("_schedule_held_inbound_redispatch", ())
                .await?;
        }
        result.map(drop)
    }

    /// `false` means that an event failed. It must not start the next run at once, or it would fail without an end.
    async fn send_in_order(&self, events: &[Live<'a>]) -> Done<bool> {
        for (number, event) in events.iter().enumerate() {
            let rest = &events[number..];
            if self.is_final().await? || self.drops().await? {
                self.hold_again(rest, "redispatch-interrupted").await?;
                return Ok(true);
            }
            let Err(error) = self.it.call::<()>("handle_message", [event]).await else {
                continue;
            };
            if error.is_cancel() {
                self.hold_again(rest, "redispatch-cancelled").await?;
                return Err(error);
            }
            let (size, shown) = (
                size_of(event).await?,
                Problem::new(&self.it, error).await?.shown,
            );
            tracing::error!(
                "[Telegram] Failed to redispatch held inbound ({size} chars); re-holding: {shown}"
            );
            self.hold_again(rest, "redispatch-failed").await?;
            return Ok(false);
        }
        Ok(true)
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:_insert_by_arrival",
        &[
            ".held[_telegram_arrival_seq]",
            ".event._telegram_arrival_seq"
        ],
        |call| async {
            let (held, event) = (Live::argument(call, "held"), Live::argument(call, "event"));
            let others: Vec<Value> = call
                .need(".held[_telegram_arrival_seq]")
                .unwrap_or_default();
            let place = call
                .need::<Value>(".event._telegram_arrival_seq")
                .as_ref()
                .and_then(Value::as_i64);
            let is_later = |other: &Value| {
                let other = other.get(PLACE).and_then(Value::as_i64).unwrap_or(-1);
                place.is_some_and(|place| other > place)
            };
            match others.iter().position(is_later) {
                Some(number) => held.call("insert", (number, event)).await,
                None => held.call::<()>("append", [event]).await,
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.stop_inbound",
        |call| async { Adapter::of(call).stop_way_in().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.settle_inbound_for_restart",
        |call| async { Adapter::of(call).settle().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.\
         _recover_after_restart_barrier_failure",
        &["name"],
        |call, reason: String| async {
            let adapter = Adapter::of(call);
            if !adapter.is_same_app(&Live::argument(call, "app")).await? || adapter.drops().await? {
                return Ok(());
            }
            let message = format!("Telegram {reason}; recovering without restarting the gateway");
            adapter
                .it
                .call(
                    "_go_fatal_network",
                    (&message, "[%s] %s", adapter.name(), &message),
                )
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.resume_inbound_after_restart",
        |call| async { Adapter::of(call).resume().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._settle_delayed_inbound",
        |call| async { Adapter::of(call).settle_batches().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._schedule_held_inbound_redispatch",
        |call| async { Adapter::of(call).send_held_later().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._note_arrival",
        &[".event._telegram_arrival_seq"],
        |call| async {
            if call
                .need::<Value>(".event._telegram_arrival_seq")
                .is_some_and(|place| !place.is_null())
            {
                return Ok(());
            }
            let event = Live::argument(call, "event");
            let all = Object::name(&format!("{MODULE}:_ARRIVALS"));
            event
                .set(
                    PLACE,
                    json!({(NEW.as_str()): "builtins:next", "args": [all], "named": {}}),
                )
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.holds_unadmitted_input",
        |call| async {
            let near = Live::argument(call, "self");
            let fields = BATCH_TASKS[..2]
                .iter()
                .chain(&BATCHES[..2])
                .chain(&["_committed_flush_tasks", HELD]);
            let fields: Vec<Value> = fields
                .map(|name| json!({(NEW.as_str()): "builtins:getattr", "args": [near, name, null], "named": {}}))
                .collect();
            near.function::<bool>("builtins:any", [fields]).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._salvage_buffered_inbound",
        |call| async {
            let near = Live::argument(call, "self");
            let places = [
                "media-group-teardown",
                "photo-batch-teardown",
                "text-batch-teardown",
            ];
            for (field, place) in BATCHES.into_iter().zip(places).rev() {
                let events = near.part(field).await?;
                let keys: Vec<Value> = near.function("builtins:list", [&events]).await?;
                for key in keys {
                    // An event that another part already took does not come here again.
                    let event = events.part_of("pop", [key]).await?;
                    near.call_named::<()>("_hold_inbound_event", [event], json!({"where": place}))
                        .await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._hold_inbound_event",
        &[MOST],
        |call, schedule: Truth| async {
            let place: String = call.get("where").ok_or_else(for_python)?;
            Adapter::of(call)
                .hold_event(&Live::argument(call, "event"), &place, schedule.0)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.adopt_held_inbound",
        |call| async {
            Adapter::of(call)
                .adopt(&Live::argument(call, "predecessor"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._adopt_held_event",
        |call, schedule: Truth| async {
            let (near, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            let place: String = call.get("where").ok_or_else(for_python)?;
            if event.child("source").await?.is_some() {
                // Only the way out changes. The profile and the rights stay as they are.
                let link = near.other("weakref:ref").part_of("", [&near]).await?;
                event.set("source._transport_adapter_ref", link).await?;
            }
            let named = json!({"where": place, "schedule": schedule.0});
            near.call_named::<()>("_hold_inbound_event", [event], named)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._rehold_from",
        |call, idx: usize| async {
            let near = Live::argument(call, "self");
            let place: String = call.get("where").ok_or_else(for_python)?;
            for event in all_in(&Live::argument(call, "events"))
                .await?
                .into_iter()
                .skip(idx)
            {
                let named = json!({"where": place, "schedule": false});
                near.call_named::<()>("_hold_inbound_event", [event], named)
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._redispatch_held_inbound",
        |call| async {
            Adapter::of(call)
                .send_held(Live::optional(call, "prior"))
                .await
        }
    ),
];
