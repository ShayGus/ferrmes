//! The stop of the adapter, and the state that the rest of Hermes sees.
//!
//! A dead connection can make each step of the library wait without an end. So each step has a limit of time, and the
//! stop goes on without a step that does not end.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    errors::Problem,
    polling::{CHECK, IS_BROKEN, NEWS, ROUND, TAKES_NEWS},
    received::change,
    recovery::{HEARTBEAT, RECOVERY},
    tasks::{cancel_in, is_running},
};
use crate::gateway::{
    delivery::caught,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Object, Truth, Tuple},
    },
};

/// Events of this adapter do not go to a chat any more. They wait for the next connection.
const DROPS: &str = "_drop_delayed_deliveries";
/// The task that does the slow work after a start.
pub(super) const AFTER_START: &str = "_post_connect_task";
pub(super) const NAMES: &str = "_bot_identity_refresh_task";
pub(super) const HELD: &str = "_held_inbound_events";
pub(super) const HELD_TASK: &str = "_held_inbound_redispatch_task";
/// The base of all chat apps in Hermes.
const BASE: &str = "gateway.platforms.base:BasePlatformAdapter";

/// The lists of tasks that give a batch to the chat, and the lists of the batches.
pub(super) const BATCH_TASKS: [&str; 3] = [
    "_media_group_tasks",
    "_pending_photo_batch_tasks",
    "_pending_text_batch_tasks",
];
pub(super) const BATCHES: [&str; 3] = [
    "_media_group_events",
    "_pending_photo_batches",
    "_pending_text_batches",
];

fn step_limit() -> Object {
    Object::name(&format!("{ADAPTER}:_DISCONNECT_STEP_TIMEOUT"))
}

async fn this_task<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    near.other("asyncio:current_task").later("", ()).await
}

/// `asyncio.gather(...)` for the tasks that the event loop can wait for. The others are test doubles.
async fn all_of<'a>(near: &Live<'a>, tasks: &[Live<'a>]) -> Done<Option<Live<'a>>> {
    let mut real = Vec::new();
    for task in tasks {
        let is = async |check: &str| near.function::<bool>(check, [task]).await;
        if is("asyncio:isfuture").await? || is("asyncio:iscoroutine").await? {
            real.push(task);
        }
    }
    if real.is_empty() {
        return Ok(None);
    }
    near.other("asyncio:gather")
        .later_named("", real, json!({"return_exceptions": true}))
        .await
}

impl<'a> Adapter<'a> {
    /// The tasks of a list that still work, without this one.
    async fn live_tasks(&self, all: &Live<'a>, this: Option<&Live<'a>>) -> Done<Vec<Live<'a>>> {
        let found = self.it.part_of("_collect_live_tasks", (all, this)).await?;
        let mut tasks = Vec::new();
        for number in 0..found.length().await? {
            tasks.extend(found.item(number).await?);
        }
        Ok(tasks)
    }

    /// One step of the stop, with its limit of time.
    async fn step_of_stop(&self, work: Option<Live<'a>>, what: &str) -> Done<()> {
        self.it
            .call("_await_disconnect_step", (work, step_limit(), what))
            .await
    }

    async fn list_of(&self, fields: &[&str]) -> Done<Live<'a>> {
        let list = self.it.other("builtins:list").part_of("", ()).await?;
        for field in fields {
            if let Some(task) = self.it.child(field).await? {
                list.call::<()>("append", [task]).await?;
            }
        }
        Ok(list)
    }

    /// Stops all tasks that would give messages to a chat later, and keeps their messages for the next connection.
    async fn stop_batches(&self) -> Done<()> {
        let near = &self.it;
        let this = this_task(near).await?;
        let all = self.list_of(&[RECOVERY, CHECK, HELD_TASK]).await?;
        for field in BATCH_TASKS.into_iter().chain(["_committed_flush_tasks"]) {
            if let Some(tasks) = near.child(field).await? {
                all.call::<()>("extend", [tasks.part_of("values", ()).await?])
                    .await?;
            }
        }
        let tasks = self.live_tasks(&all, this.as_ref()).await?;
        let end = all_of(near, &tasks).await?;
        for task in &tasks {
            task.call::<Value>("cancel", ()).await?;
        }
        if let Some(end) = end {
            near.function::<()>("asyncio:wait_for", (end, None::<()>))
                .await?;
        }
        if near.call::<Truth>("_is_permanent_fatal", ()).await?.0 {
            let mut left = 0;
            for field in BATCHES {
                left += near.part(field).await?.length().await?;
            }
            if left > 0 {
                tracing::warn!(
                    "[Telegram] Non-retryable fatal teardown; discarding {left} pending inbound batch(es)"
                );
            }
        } else {
            near.call::<()>("_salvage_buffered_inbound", ()).await?;
        }
        for field in BATCH_TASKS.into_iter().chain(BATCHES) {
            near.call::<()>(&format!("{field}.clear"), ()).await?;
        }
        near.call(
            "_clear_task_attrs_except",
            (this, RECOVERY, CHECK, HELD_TASK),
        )
        .await
    }

    /// Waits for one step. `false` means that it did not end, and that nobody waits for it any more.
    async fn wait_for_step(&self, work: Live<'a>, limit: f64, what: &str) -> Done<bool> {
        let near = &self.it;
        let task = near
            .other("asyncio:ensure_future")
            .later("", [work])
            .await?
            .ok_or_else(for_python)?;
        let leave = async || {
            task.call::<Value>("cancel", ()).await?;
            // The task can still end with an error. This function reads it.
            let see = Object::name(&format!("{ADAPTER}:_consume_abandoned_task"));
            task.call::<()>("add_done_callback", [see]).await
        };
        let most = (limit > 0.0).then_some(limit);
        let wait = near.other("asyncio:wait");
        match wait
            .call_named::<()>("", [[&task]], json!({"timeout": most}))
            .await
        {
            Err(error) if error.is_cancel() => {
                leave().await?;
                return Err(error);
            }
            result => result?,
        }
        if is_running(Some(&task)).await? {
            leave().await?;
            tracing::warn!(
                "[{}] {what} timed out after {limit:.1}s during disconnect; continuing teardown",
                self.name()
            );
            return Ok(false);
        }
        match task.call::<()>("result", ()).await {
            Err(error) if !error.is_cancel() => Err(error),
            _ => Ok(true),
        }
    }

    /// Closes the way in: no answer of an older call counts from now on.
    pub(super) async fn close_way_in(&self) -> Done<()> {
        let near = &self.it;
        let round: i64 = near.known_field(ROUND).await?.unwrap_or_default();
        let news = near.other("asyncio:Event").part_of("", ()).await?;
        let state = [
            ("_polling_teardown_started", true.into()),
            (TAKES_NEWS, false.into()),
            (ROUND, (round + 1).into()),
            (NEWS, json!(news)),
        ];
        change(near, state).await
    }

    async fn stop(&self) -> Done<()> {
        let near = &self.it;
        // This comes first, so that no batch goes to a chat from now on.
        near.call::<()>("_mark_disconnected", ()).await?;
        self.close_way_in().await?;
        near.set(IS_BROKEN, true).await?;
        // Another program can take the bot now, also when a step below waits.
        near.call::<()>("_release_platform_lock", ()).await?;
        let this = this_task(near).await?;
        let tasks = self
            .live_tasks(&self.list_of(&[RECOVERY, CHECK]).await?, this.as_ref())
            .await?;
        for task in &tasks {
            task.call::<Value>("cancel", ()).await?;
        }
        if let Some(end) = all_of(near, &tasks).await? {
            self.step_of_stop(Some(end), "lifecycle-task cancel")
                .await?;
        }
        near.call::<()>("_clear_task_attrs_except", (this, RECOVERY, CHECK))
            .await?;
        // The end of a task can change these fields.
        change(near, [(TAKES_NEWS, false.into()), (IS_BROKEN, true.into())]).await?;
        let task = near.child(AFTER_START).await?;
        if is_running(task.as_ref()).await? {
            cancel_in(near, AFTER_START).await?;
            let end = near.other("asyncio:gather").later_named(
                "",
                [task],
                json!({"return_exceptions": true}),
            );
            self.step_of_stop(end.await?, "post-connect cancel").await?;
        }
        near.set(AFTER_START, None::<()>).await?;
        near.call::<()>("_cancel_task_attr", (HEARTBEAT, "heartbeat cancel"))
            .await?;
        near.call::<()>("_cancel_task_attr", (NAMES, "identity-refresh cancel"))
            .await?;
        // The bot can only tell that it goes while it has a connection.
        let tell = async {
            let work = near
                .later_named("_set_status_indicator", (), json!({"online": false}))
                .await?;
            self.step_of_stop(work, "status-indicator update").await
        };
        drop(caught(tell.await)?);
        let work = near.later("_cancel_pending_delivery_tasks", ()).await?;
        self.step_of_stop(work, "pending-delivery cancel").await?;
        if let Some(app) = near.child("_app").await?
            && let Err(error) = caught(self.stop_app(&app).await)?
        {
            let shown = Problem::new(near, error).await?.safe_text().await;
            tracing::warn!(
                "[{}] Error during Telegram disconnect: {shown}",
                self.name()
            );
        }
        change(near, [("_app", Value::Null), ("_bot", Value::Null)]).await?;
        // The adapter that takes this place reads what this one wrote.
        near.function::<()>(&format!("{ADAPTER}:land_persisted_state"), [near])
            .await?;
        tracing::info!("[{}] Disconnected from Telegram", self.name());
        Ok(())
    }

    async fn stop_app(&self, app: &Live<'a>) -> Done<()> {
        let is_on = async |field: &str| {
            Ok::<_, HermesError>(
                app.known_field::<Truth>(field)
                    .await?
                    .is_some_and(|is_on| is_on.0),
            )
        };
        if is_on("updater").await? && is_on("updater.running").await? {
            let stop = async {
                let work = app.later("updater.stop", ()).await?;
                let limit = Object::name(&format!("{ADAPTER}:_UPDATER_STOP_TIMEOUT"));
                self.it
                    .call::<()>("_await_disconnect_step", (work, limit, "updater.stop()"))
                    .await
            };
            if let Err(error) = caught(stop.await)? {
                let shown = Problem::new(&self.it, error).await?.safe_text().await;
                tracing::warn!(
                    "[{}] updater.stop() failed during disconnect: {shown}",
                    self.name()
                );
            }
        }
        if is_on("running").await? {
            self.step_of_stop(app.later("stop", ()).await?, "app.stop()")
                .await?;
        }
        self.step_of_stop(app.later("shutdown", ()).await?, "app.shutdown()")
            .await
    }

    /// Notes a fault that ends the adapter. If it is final, the messages that wait have no way to a chat.
    async fn note_fatal(&self, code: &str, message: &str, retryable: &Value) -> Done<()> {
        let near = &self.it;
        near.set(DROPS, true).await?;
        let note = near.other(&format!("{BASE}._set_fatal_error"));
        note.call_named::<()>("", (near, code, message), json!({"retryable": retryable}))
            .await?;
        if crate::gateway::rules::values::is_true(retryable) {
            return Ok(());
        }
        let Some(held) = near.child(HELD).await? else {
            return Ok(());
        };
        let count = held.length().await?;
        if count > 0 {
            held.call::<()>("clear", ()).await?;
            tracing::warn!(
                "[Telegram] Non-retryable fatal ({code}); discarding {count} held inbound message(s)"
            );
        }
        Ok(())
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._collect_live_tasks",
        |call| async {
            let (all, this) = (
                Live::argument(call, "candidates"),
                Live::optional(call, "current_task"),
            );
            let all = all.other("builtins:list").part_of("", [&all]).await?;
            let mut found: Vec<Live<'_>> = Vec::new();
            'next: for number in 0..all.length().await? {
                let Some(task) = all.item(number).await? else {
                    continue;
                };
                if !task.is_true().await? || !is_running(Some(&task)).await? {
                    continue;
                }
                for other in this.iter().chain(&found) {
                    if other.same(&task).await? {
                        continue 'next;
                    }
                }
                found.push(task);
            }
            Ok::<_, HermesError>(found)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._clear_task_attrs_except",
        |call, attrs: Tuple<Vec<String>>| async {
            let near = Live::argument(call, "self");
            let this = Live::optional(call, "current_task");
            for field in &attrs.items {
                let is_this = match (near.child(field).await?, &this) {
                    (Some(task), Some(this)) => task.same(this).await?,
                    _ => false,
                };
                if !is_this {
                    near.set(field, None::<()>).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cancel_pending_delivery_tasks",
        |call| async { Adapter::of(call).stop_batches().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._await_disconnect_step",
        &["name"],
        |call, timeout: f64, step: String| async {
            Adapter::of(call)
                .wait_for_step(Live::argument(call, "awaitable"), timeout, &step)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._restart_task_attr",
        |call, attr: String| async {
            let near = Live::argument(call, "self");
            cancel_in(&near, &attr).await?;
            let work = Live::argument(call, "coro");
            let task = near
                .other("asyncio:ensure_future")
                .later("", [work])
                .await?;
            near.set(&attr, task).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cancel_task_attr",
        |call, attr: String, label: String| async {
            let adapter = Adapter::of(call);
            let task = adapter.it.child(&attr).await?;
            if is_running(task.as_ref()).await? {
                cancel_in(&adapter.it, &attr).await?;
                adapter.step_of_stop(task, &label).await?;
            }
            adapter.it.set(&attr, None::<()>).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.disconnect",
        &["name"],
        |call| async { Adapter::of(call).stop().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._mark_connected",
        |call| async {
            let near = Live::argument(call, "self");
            near.set(DROPS, false).await?;
            near.function::<()>(&format!("{BASE}._mark_connected"), [&near])
                .await?;
            // Telegram does not send these messages again.
            near.call::<()>("_schedule_held_inbound_redispatch", ())
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._mark_disconnected",
        |call| async {
            let near = Live::argument(call, "self");
            near.set(DROPS, true).await?;
            near.function::<()>(&format!("{BASE}._mark_disconnected"), [&near])
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._set_fatal_error",
        |call, code: String, message: String, retryable: Value| async {
            Adapter::of(call)
                .note_fatal(&code, &message, &retryable)
                .await
        }
    ),
];
