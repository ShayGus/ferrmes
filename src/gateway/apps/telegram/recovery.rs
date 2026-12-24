//! What the adapter does when the calls that get the messages end with an error.
//!
//! It stops these calls, waits, closes their old connections, and starts them again. The connections for sending stay.
//! After too many tries, or when the library does not stop, Hermes builds a new adapter.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    errors::Problem,
    polling::{CONFLICTS, ENDED, FAULTS, IS_BROKEN, STALL},
    received::change,
    tasks::{event_loop, is_running, is_this_task, keep, start, with_limit},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Object, Truth},
    },
};

/// The task that brings the calls back.
pub(super) const RECOVERY: &str = "_polling_error_task";
/// The last call of the library before it stops to get messages.
const LAST_CALL: &str = "updater._Updater__polling_cleanup_cb";
pub(super) const HEARTBEAT: &str = "_polling_heartbeat_task";
const CONFLICT: &str = "telegram_polling_conflict";
const CLOSE_OLD: &str = "plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client.\
                         <locals>._orphan_aclose";

const MOST_FAULTS: i64 = 10;
/// The first wait after a fault of the connection, and the longest one, in seconds.
const FIRST_WAIT: i64 = 5;
const LONGEST_WAIT: i64 = 60;
const MOST_CONFLICTS: i64 = 5;

/// The seconds to wait after a conflict. Telegram holds the call of another program for about 30 seconds.
const fn conflict_wait(conflict: i64) -> i64 {
    10 + conflict * 10
}

impl<'a> Adapter<'a> {
    /// The text of an error without secrets, also without the login of the proxy.
    async fn told(&self, error: &HermesError) -> Done<String> {
        let near = &self.it;
        let proxy: Value = near
            .known_field("_ptb_proxy_url")
            .await?
            .unwrap_or_default();
        near.function(
            &format!("{ADAPTER}:_redact_telegram_error_text"),
            (error, proxy),
        )
        .await
    }

    async fn is_recovering(&self) -> Done<bool> {
        is_running(self.it.child(RECOVERY).await?.as_ref()).await
    }

    /// Whether another part of Hermes gave this adapter up.
    async fn is_dead(&self) -> Done<bool> {
        self.it
            .field::<Truth>("has_fatal_error")
            .await
            .map(|is_it| is_it.0)
    }

    /// Starts the way back in its own task, if none works.
    async fn recover_later(&self, error: HermesError, reason: &str) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? || self.is_dead().await? {
            return Ok(());
        }
        let (own, is_stall) = (self.name(), is_a(near, &error, &[STALL]).await?);
        let shown = Problem::new(near, error.clone()).await?.safe_text().await;
        if near.call::<Truth>("_recovery_in_flight", ()).await?.0 {
            tracing::debug!(
                "[{own}] Telegram polling recovery already scheduled; ignoring {reason}: {shown}"
            );
            return Ok(());
        }
        near.set(IS_BROKEN, true).await?;
        if near
            .known_field::<Truth>("_running")
            .await?
            .is_some_and(|is_on| is_on.0)
        {
            near.call::<()>("_mark_degraded", ()).await?;
        }
        if is_stall {
            tracing::warn!(
                "[{own}] Telegram polling stall confirmed ({reason}); handing off to the supervisor for an adapter \
                 rebuild. Error: {shown}"
            );
        } else {
            tracing::warn!(
                "[{own}] Telegram polling degraded ({reason}); gateway stays alive and will retry. Error: {shown}"
            );
        }
        let work = near.later("_handle_polling_network_error", [error]).await?;
        near.call("_spawn_polling_recovery", (event_loop(near).await?, work))
            .await
    }

    /// Gives this adapter up. Hermes builds a new one.
    async fn give_up(&self, message: &str, note: &str) -> Done<()> {
        let line = format!("[%s] %s{note}");
        self.it
            .call("_go_fatal_network", (message, line, self.name(), message))
            .await
    }

    /// Stops the library before a new start. `false` means that it did not stop, and that the adapter is given up.
    async fn stop_library(
        &self,
        app: Option<&Live<'a>>,
        what: &str,
        skips_last_call: bool,
    ) -> Done<bool> {
        let work = async {
            let Some(app) = app else {
                return Ok(true);
            };
            if !app
                .known_field::<Truth>("updater.running")
                .await?
                .is_some_and(|is_on| is_on.0)
            {
                return Ok(true);
            }
            // This last call would use the connection that just broke, and wait for its limit.
            if skips_last_call && app.child(LAST_CALL).await?.is_some() {
                let sleep = Object::name("asyncio:sleep");
                let nothing =
                    json!({(NEW.as_str()): "functools:partial", "args": [sleep, 0], "named": {}});
                app.set(LAST_CALL, nothing).await?;
            }
            let stop = app.later("updater.stop", ()).await?;
            let Err(error) = with_limit(&self.it, stop, "_UPDATER_STOP_TIMEOUT", json!({})).await
            else {
                return Ok(true);
            };
            if !is_a(&self.it, &error, &["builtins:TimeoutError"]).await? {
                return Err(error);
            }
            let message = format!(
                "Telegram updater.stop() did not finish before the {what} deadline; rebuilding the adapter instead of \
                 reusing an Updater whose lifecycle lock may still be held."
            );
            self.give_up(&message, " (likely CLOSE-WAIT socket)")
                .await?;
            Ok(false)
        };
        Ok(caught(work.await)?.unwrap_or(true))
    }

    /// The way back after a fault of the connection. Each try waits longer.
    async fn reconnect(&self, error: HermesError) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? || self.is_dead().await? {
            return Ok(());
        }
        let own = self.name();
        if is_a(near, &error, &[STALL]).await? {
            let shown = Problem::new(near, error).await?.safe_text().await;
            let message = format!(
                "Telegram polling stall confirmed ({shown}); rebuilding the adapter instead of reusing a wedged \
                 Updater/dispatcher in place."
            );
            return self
                .give_up(&message, " (rebuilding adapter via supervisor)")
                .await;
        }
        let attempt = near.field::<i64>(FAULTS).await? + 1;
        change(near, [(FAULTS, attempt.into()), (IS_BROKEN, true.into())]).await?;
        let shown = self.told(&error).await?;
        if attempt > MOST_FAULTS {
            let message = format!(
                "Telegram polling could not reconnect after {MOST_FAULTS} network error retries. Escalating to \
                 gateway recovery."
            );
            let line = "[%s] %s Last error: %s";
            return near
                .call("_go_fatal_network", (&message, line, own, &message, shown))
                .await;
        }
        let doubled = u32::try_from(attempt - 1)
            .ok()
            .and_then(|times| FIRST_WAIT.checked_mul(1_i64.checked_shl(times)?));
        let wait = doubled.unwrap_or(LONGEST_WAIT).min(LONGEST_WAIT);
        tracing::warn!(
            "[{own}] Telegram network error (attempt {attempt}/{MOST_FAULTS}), reconnecting in {wait}s. Error: {shown}"
        );
        self.sleep(&wait.into()).await?;
        if self.is_ending().await? {
            return Ok(());
        }
        // The stop of the adapter can take the field away while this waits.
        let app = near.child("_app").await?;
        let named = json!({"skip_read_receipt_cleanup": true});
        let is_stopped: Truth = near
            .call_named(
                "_stop_updater_or_go_fatal",
                (&app, "network-recovery"),
                named,
            )
            .await?;
        if !is_stopped.0 || self.is_ending().await? {
            return Ok(());
        }
        // The start uses the connections for sending too. A request that waited for a free one never left.
        if near
            .call::<Truth>("_looks_like_pool_timeout", [&error])
            .await?
            .0
        {
            near.call::<()>("_drain_general_connections_after_pool_timeout", ())
                .await?;
        }
        if self.is_ending().await? {
            return Ok(());
        }
        near.call::<()>("_drain_polling_connections", ()).await?;
        if self.is_ending().await? {
            return Ok(());
        }
        let Err(error) = caught(self.start_again(app.as_ref(), "reconnect").await)? else {
            tracing::info!(
                "[{own}] Telegram polling restarted after network error (attempt {attempt}); health pending \
                 getUpdates progress"
            );
            return Ok(());
        };
        if is_a(near, &error, &[ENDED]).await? || self.is_ending().await? {
            return Ok(());
        }
        tracing::warn!(
            "[{own}] Telegram polling reconnect failed: {}",
            self.told(&error).await?
        );
        // No error comes from calls that do not run, so the next try starts here.
        if !self.is_dead().await? && !self.is_ending().await? {
            let next = near.later("_handle_polling_network_error", [error]).await?;
            let next = near
                .other("asyncio:ensure_future")
                .later("", [next])
                .await?
                .ok_or_else(for_python)?;
            keep(near, &next).await?;
            near.set(RECOVERY, next).await?;
        }
        Ok(())
    }

    async fn start_again(&self, app: Option<&Live<'a>>, what: &str) -> Done<()> {
        let Some(app) = app else {
            let text = format!("Telegram application was torn down during {what}");
            return Err(HermesError::new("builtins:RuntimeError", text));
        };
        let on_error = self.it.child("_polling_error_callback_ref").await?;
        let named = json!({"drop_pending_updates": false, "error_callback": on_error});
        self.it
            .part_of_named("_start_polling_once", [app], named)
            .await
            .map(drop)
    }

    /// The way back after a conflict: another program gets the messages of this bot, or the last run of this one does.
    async fn wait_for_the_other(&self, error: HermesError) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? || self.is_given_up_for_a_conflict().await? {
            return Ok(());
        }
        let own = self.name();
        let conflict = near.field::<i64>(CONFLICTS).await? + 1;
        let quiet = [
            ("_polling_conflict_quiet_since", Value::Null),
            ("_polling_conflict_quiet_banked", 0.0.into()),
        ];
        near.set(CONFLICTS, conflict).await?;
        change(near, quiet).await?;
        if conflict <= MOST_CONFLICTS {
            let (wait, shown) = (
                conflict_wait(conflict),
                Problem::new(near, error.clone()).await?.safe_text().await,
            );
            tracing::warn!(
                "[{own}] Telegram polling conflict ({conflict}/{MOST_CONFLICTS}) — previous session still held open \
                 on Telegram's servers. Waiting {wait}s for it to expire. Error: {shown}"
            );
            let app = near.child("_app").await?;
            if !near
                .call::<Truth>("_stop_updater_or_go_fatal", (app, "conflict-retry"))
                .await?
                .0
            {
                return Ok(());
            }
            self.sleep(&wait.into()).await?;
            if self.is_ending().await? {
                return Ok(());
            }
            near.call::<()>("_drain_polling_connections", ()).await?;
            if self.is_ending().await? {
                return Ok(());
            }
            let app = near.child("_app").await?;
            if app.is_none() {
                return self.start_again(None, "conflict reconnect").await;
            }
            // The messages from the time of the conflict stay at Telegram until the bot gets them.
            let Err(error) = caught(self.start_again(app.as_ref(), "conflict reconnect").await)?
            else {
                let conflict: i64 = near.field(CONFLICTS).await?;
                tracing::info!(
                    "[{own}] Telegram polling restarted after conflict retry {conflict}/{MOST_CONFLICTS}; health \
                     pending getUpdates progress"
                );
                return Ok(());
            };
            if is_a(near, &error, &[ENDED]).await? || self.is_ending().await? {
                return Ok(());
            }
            let conflict: i64 = near.field(CONFLICTS).await?;
            tracing::warn!(
                "[{own}] Telegram polling retry {conflict}/{MOST_CONFLICTS} failed: {}. Scheduling next attempt.",
                self.told(&error).await?
            );
            if conflict < MOST_CONFLICTS && !self.is_ending().await? {
                let next = near.later("_handle_polling_conflict", [error]).await?;
                return near.call("_restart_polling_in_task", [next]).await;
            }
        }
        if self.is_ending().await? {
            return Ok(());
        }
        self.give_up_for_a_conflict(&error).await
    }

    async fn is_given_up_for_a_conflict(&self) -> Done<bool> {
        Ok(self.is_dead().await? && self.it.field::<Value>("fatal_error_code").await? == CONFLICT)
    }

    /// The other program did not go away. Hermes tries again later, because this can end.
    async fn give_up_for_a_conflict(&self, error: &HermesError) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        let seconds: i64 = (1..=MOST_CONFLICTS).map(conflict_wait).sum();
        let message = format!(
            "Telegram polling could not recover after {MOST_CONFLICTS} retries ({seconds}s total wait). The previous \
             gateway session is still held open on Telegram's servers, or another process is using the same bot \
             token. Retrying in the background; it reconnects automatically once the competing getUpdates session \
             expires. If it never recovers, check for another Hermes or OpenClaw instance using this token."
        );
        tracing::error!(
            "[{own}] {message} Original error: {}",
            self.told(error).await?
        );
        // Another try can come here too. Only the first one tells Hermes.
        let is_told = self.is_given_up_for_a_conflict().await?;
        near.call_named::<()>(
            "_set_fatal_error",
            (CONFLICT, &message),
            json!({"retryable": true}),
        )
        .await?;
        let stop = async {
            if near
                .known_field::<Truth>("_app.updater")
                .await?
                .is_some_and(|updater| updater.0)
            {
                let stop = near.later("_app.updater.stop", ()).await?;
                with_limit(near, stop, "_UPDATER_STOP_TIMEOUT", json!({})).await?;
            }
            Ok(())
        };
        if let Err(error) = caught(stop.await)? {
            if is_a(near, &error, &["builtins:TimeoutError"]).await? {
                tracing::warn!(
                    "[{own}] updater.stop() timed out after exhausting conflict retries (likely CLOSE-WAIT socket); \
                     proceeding to fatal notify"
                );
            } else {
                let shown = Problem::new(near, error).await?.shown;
                tracing::warn!(
                    "[{own}] Failed stopping Telegram updater after exhausting conflict retries: {shown}"
                );
            }
        }
        if !is_told {
            near.call::<()>("_handoff_polling_fatal_error", ()).await?;
        }
        Ok(())
    }

    /// Tells Hermes that the adapter is given up. The stop of the adapter must not cancel the task that says so.
    async fn hand_over(&self) -> Done<()> {
        for field in [RECOVERY, HEARTBEAT] {
            if is_this_task(&self.it, field).await? {
                self.it.set(field, None::<()>).await?;
            }
        }
        self.it.call("_notify_fatal_error", ()).await
    }

    /// Stops the retries of the library at once. If they go on, two of them run, and that is a new conflict.
    async fn stop_retries(&self) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        if !near
            .known_field::<Truth>("_app")
            .await?
            .is_some_and(|app| app.0)
        {
            return Ok(());
        }
        let Some(updater) = near.child("_app.updater").await? else {
            return Ok(());
        };
        for name in [
            "_Updater__polling_task_stop_event",
            "_polling_task_stop_event",
        ] {
            let Some(stop) = updater.child(name).await? else {
                continue;
            };
            if stop.is_one_of(&["asyncio:Event"]).await? {
                if !stop.call::<bool>("is_set", ()).await? {
                    stop.call::<()>("set", ()).await?;
                    tracing::debug!("[{own}] Disarmed PTB polling retry loop via {name}");
                }
                return Ok(());
            }
        }
        tracing::debug!(
            "[{own}] Could not disarm PTB polling retry loop (stop_event not found on this PTB version); falling back \
             to async stop()"
        );
        Ok(())
    }

    /// One of the two groups of connections of the library: 0 gets the messages, and 1 does all other calls.
    async fn connections(&self, bot: Option<Live<'a>>, number: usize) -> Done<Option<Live<'a>>> {
        let Some(bot) = bot else {
            return Ok(None);
        };
        let group = async { bot.part("_request").await?.item(number).await };
        Ok(caught(group.await)?.unwrap_or(None))
    }

    async fn step(&self, group: &Live<'a>, what: &str, failure: &str) -> Done<bool> {
        let work = group.later(what, ()).await?;
        self.it
            .call::<Truth>("_bounded_request_step", (work, failure))
            .await
            .map(|is_done| is_done.0)
    }

    /// Closes the connections that get the messages, and opens new ones. Dead ones can fill the pool.
    async fn renew_polling_connections(&self) -> Done<()> {
        let near = &self.it;
        if !near
            .known_field::<Truth>("_app.bot")
            .await?
            .is_some_and(|bot| bot.0)
        {
            return Ok(());
        }
        let Some(group) = self.connections(near.child("_app.bot").await?, 0).await? else {
            return Ok(());
        };
        let replace = async || {
            near.call::<()>("_orphan_and_rebuild_polling_client", [&group])
                .await
        };
        if !self
            .step(
                &group,
                "shutdown",
                "Polling request shutdown failed/timed out (non-fatal)",
            )
            .await?
        {
            replace().await?;
        }
        if self
            .step(
                &group,
                "initialize",
                "Polling request re-initialize failed/timed out (non-fatal)",
            )
            .await?
        {
            tracing::debug!(
                "[{}] Polling request pool drained before reconnect",
                self.name()
            );
            return Ok(());
        }
        replace().await
    }

    /// The same for the other calls, after one that never left. So nothing goes out two times.
    async fn renew_other_connections(&self) -> Done<()> {
        let near = &self.it;
        let bot = match near.child("_app.bot").await? {
            Some(bot) => Some(bot),
            None => near.child("_bot").await?,
        };
        let Some(group) = self.connections(bot, 1).await? else {
            return Ok(());
        };
        let work = async {
            let failure =
                "General request shutdown failed/timed out after pool timeout (non-fatal)";
            self.step(&group, "shutdown", failure).await?;
            let failure =
                "General request re-initialize failed/timed out after pool timeout (non-fatal)";
            if self.step(&group, "initialize", failure).await? {
                tracing::warn!(
                    "[{}] General request pool drained after Telegram pool timeout",
                    self.name()
                );
            }
            Ok(())
        };
        near.part_of("_get_general_request_drain_lock", ())
            .await?
            .hold("", work)
            .await
    }

    async fn lock_of_connections(&self) -> Done<Live<'a>> {
        const LOCK: &str = "_general_request_drain_lock";
        if let Some(lock) = self.it.child(LOCK).await? {
            return Ok(lock);
        }
        let lock = self.it.other("asyncio:Lock").part_of("", ()).await?;
        self.it.set(LOCK, &lock).await?;
        Ok(lock)
    }

    /// Gives the library a new client, because the old one does not close. The old one closes later, in its own task.
    async fn replace_client(&self, group: &Live<'a>) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        let Some(old) = group.child("_client").await? else {
            return Ok(());
        };
        let Some(build) = group.child("_build_client").await? else {
            return Ok(());
        };
        let is_closed = old
            .known_field::<Truth>("is_closed")
            .await?
            .is_none_or(|is_it| is_it.0);
        if is_closed || !near.function::<bool>("builtins:callable", [&build]).await? {
            return Ok(());
        }
        let work = async { group.set("_client", build.make("", ()).await?).await };
        if caught(work.await)?.is_err() {
            tracing::debug!("[{own}] Failed to rebuild polling HTTP client after hung drain");
            return Ok(());
        }
        tracing::warn!(
            "[{own}] Replaced wedged getUpdates HTTP client after drain timeout (likely CLOSE-WAIT socket)"
        );
        let work = async {
            let known = json!({"self": near, "old": old});
            let close = near
                .callback(CLOSE_OLD, known, &[])
                .await?
                .ok_or_else(for_python)?;
            let close = close.later("", ()).await?;
            let task = near
                .other("asyncio:ensure_future")
                .later("", [close])
                .await?
                .ok_or_else(for_python)?;
            keep(near, &task).await?;
            let see = Object::name(&format!("{ADAPTER}:_consume_abandoned_task"));
            task.call::<()>("add_done_callback", [see]).await
        };
        caught(work.await).map(drop)
    }

    async fn close_client(&self, old: &Live<'a>) -> Done<()> {
        let work = async {
            let Some(close) = old.child("aclose").await? else {
                return Ok(());
            };
            if self.it.function("builtins:callable", [&close]).await? {
                with_limit(
                    &self.it,
                    close.later("", ()).await?,
                    "_DRAIN_TIMEOUT",
                    json!({}),
                )
                .await?;
            }
            Ok(())
        };
        if caught(work.await)?.is_err() {
            tracing::debug!(
                "[{}] Orphan polling client aclose failed (non-fatal)",
                self.name()
            );
        }
        Ok(())
    }
}

pub(super) fn error_of(call: &Call) -> Done<HermesError> {
    call.get("error").ok_or_else(for_python)
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._recovery_in_flight",
        |call| async { Adapter::of(call).is_recovering().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._spawn_polling_recovery",
        |call| async {
            let near = Live::argument(call, "self");
            let task = Live::argument(call, "loop")
                .later("create_task", [Live::argument(call, "coro")])
                .await?;
            let task = task.ok_or_else(for_python)?;
            near.set(RECOVERY, &task).await?;
            keep(&near, &task).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._restart_polling_in_task",
        |call| async {
            let near = Live::argument(call, "self");
            let task = start(&near, Some(Live::argument(call, "coro"))).await?;
            near.set(RECOVERY, task).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._schedule_polling_recovery",
        &["name"],
        |call, reason: String| async {
            Adapter::of(call)
                .recover_later(error_of(call)?, &reason)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._go_fatal_network",
        |call, message: String, log_message: String| async {
            let near = Live::argument(call, "self");
            let line: String = near
                .function("operator:mod", (log_message, Object::argument("log_args")))
                .await?;
            tracing::error!("{line}");
            let fatal = ("telegram_network_error", message);
            near.call_named::<()>("_set_fatal_error", fatal, json!({"retryable": true}))
                .await?;
            near.call::<()>("_handoff_polling_fatal_error", ()).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._stop_updater_or_go_fatal",
        &["name"],
        |call, what: String, skip_read_receipt_cleanup: Truth| async {
            let app = Live::optional(call, "app");
            Adapter::of(call)
                .stop_library(app.as_ref(), &what, skip_read_receipt_cleanup.0)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_network_error",
        &["name"],
        |call| async { Adapter::of(call).reconnect(error_of(call)?).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_conflict",
        &["name"],
        |call| async { Adapter::of(call).wait_for_the_other(error_of(call)?).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handoff_polling_fatal_error",
        |call| async { Adapter::of(call).hand_over().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._disarm_ptb_retry_loop",
        &["name"],
        |call| async { Adapter::of(call).stop_retries().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._drain_polling_connections",
        &["name"],
        |call| async { Adapter::of(call).renew_polling_connections().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._drain_general_connections_after_pool_timeout",
        &["name"],
        |call| async { Adapter::of(call).renew_other_connections().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._get_general_request_drain_lock",
        |call| async { Adapter::of(call).lock_of_connections().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bounded_request_step",
        &["name"],
        |call, failure_msg: String| async {
            let adapter = Adapter::of(call);
            let work = Live::optional(call, "awaitable");
            let is_done =
                caught(with_limit(&adapter.it, work, "_DRAIN_TIMEOUT", json!({})).await)?.is_ok();
            if !is_done {
                tracing::debug!("[{}] {failure_msg}", adapter.name());
            }
            Ok::<_, HermesError>(is_done)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client",
        &["name"],
        |call| async {
            Adapter::of(call)
                .replace_client(&Live::argument(call, "polling_req"))
                .await
        }
    ),
    flow!(CLOSE_OLD, &["name"], |call| async {
        Adapter::of(call)
            .close_client(&Live::argument(call, "old"))
            .await
    }),
];
