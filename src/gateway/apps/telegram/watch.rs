//! The watch over a connection that looks healthy.
//!
//! A dead connection often gives no error. So the adapter asks Telegram for the name of the bot from time to time. It
//! also looks if messages wait at Telegram, if the calls for messages get answers, and if the library gives the
//! messages to the adapter.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    batches::read,
    errors::Problem,
    polling::{IS_STOPPING, LAST_NEWS, NOW, ROUND, ROUND_START, STALL},
    received::change,
    recovery::RECOVERY,
    stop::NAMES,
    tasks::{event_loop, is_running, keep, start},
};
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    python::whole_number,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Truth, is_true},
    },
};

/// The seconds between two looks. After a first sign of a fault the next look comes earlier, because a computer that
/// sleeps can be awake for less than a minute.
const PAUSE: i64 = 90;
const PAUSE_TO_CONFIRM: i64 = 30;
/// The seconds until a call counts as lost.
const PROBE_LIMIT: i64 = 15;

const WAITING: &str = "_polling_pending_stuck_count";
const STOPPED: &str = "_polling_not_running_count";
const HANDLED_BEFORE: &str = "_ingress_dispatched_seen";
const LOOKS_WITHOUT_CHANGE: &str = "_ingress_stalled_heartbeats";
/// When Telegram last told the name of the bot.
pub(super) const NAME_TIME: &str = "_bot_identity_checked_at";
const NAME_LIFE: &str = "_BOT_IDENTITY_TTL_SECONDS";

/// What one look needs from the last one.
struct Seen<'a> {
    pause: i64,
    /// The task that brings the connection back, and when the watch saw it first.
    task: Option<(Live<'a>, f64)>,
}

impl<'a> Adapter<'a> {
    async fn constant(&self, name: &str) -> Done<f64> {
        self.it.other(&format!("{ADAPTER}:{name}")).field("").await
    }

    async fn is_over(&self) -> Done<bool> {
        let [is_ending, is_dead] = self.states([IS_STOPPING, "has_fatal_error"]).await?;
        Ok(is_ending || is_dead)
    }

    /// Asks Telegram for the bot. `None` means that the object is no bot of the library.
    async fn ask_name(&self, bot: &Live<'a>, limit: Value) -> Done<Option<Option<Live<'a>>>> {
        if !can_call(bot, "get_me").await? {
            return Ok(None);
        }
        let ask = bot.later("get_me", ()).await?;
        let wait = self.it.other(&format!("{ADAPTER}:asyncio.wait_for"));
        wait.make("", (ask, limit)).await.map(Some)
    }

    async fn note_name(&self, bot: Option<&Live<'a>>) -> Done<()> {
        self.it.set(NAME_TIME, self.time().await?).await?;
        let name: Option<Value> = match bot {
            Some(bot) => bot.known_field("username").await?,
            None => None,
        };
        self.it.call("_note_bot_username", [name]).await
    }

    /// Looks again and again, until the adapter stops.
    async fn watch(&self) -> Done<()> {
        let near = &self.it;
        let mut seen = Seen {
            pause: PAUSE,
            task: None,
        };
        loop {
            match self.look(&mut seen).await {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) if error.is_cancel() => return Ok(()),
                Err(error) => {
                    let is_fault =
                        is_a(near, &error, &["builtins:TimeoutError", "builtins:OSError"]).await?
                            || near
                                .call::<Truth>("_looks_like_network_error", [&error])
                                .await?
                                .0;
                    if is_fault {
                        let reason = json!({"reason": "heartbeat probe"});
                        near.call_named::<()>("_schedule_polling_recovery", [error], reason)
                            .await?;
                    }
                    seen.pause = PAUSE;
                }
            }
        }
    }

    /// One look. `false` ends the watch.
    async fn look(&self, seen: &mut Seen<'a>) -> Done<bool> {
        let near = &self.it;
        self.sleep(&seen.pause.into()).await?;
        if self.is_over().await? {
            return Ok(false);
        }
        if self.has_stuck_recovery(seen).await? {
            return Ok(false);
        }
        let Some(bot) = near.child("_app.bot").await? else {
            return Ok(true);
        };
        if self.ask_name(&bot, PROBE_LIMIT.into()).await?.is_none() {
            return Ok(false);
        }
        self.note_name(Some(&bot)).await?;
        // The answer shows only that the way out works. The way in can still be dead.
        let is_strange: Truth = near
            .call("_probe_pending_updates", (&bot, PROBE_LIMIT))
            .await?;
        near.call::<()>("_check_polling_stall", ()).await?;
        // This check counts long pauses, so an early look does not count.
        if seen.pause == PAUSE {
            near.call::<()>("_check_ingress_dispatch_stall", ()).await?;
        }
        seen.pause = if is_strange.0 {
            PAUSE_TO_CONFIRM
        } else {
            PAUSE
        };
        Ok(true)
    }

    /// Whether the task that brings the connection back does not go on. Nothing else would start another one, so the
    /// adapter is given up then.
    async fn has_stuck_recovery(&self, seen: &mut Seen<'a>) -> Done<bool> {
        let near = &self.it;
        let Some(task) = near.child(RECOVERY).await? else {
            seen.task = None;
            return Ok(false);
        };
        if !is_running(Some(&task)).await? {
            seen.task = None;
            return Ok(false);
        }
        let now = self.time().await?;
        let since = match &seen.task {
            Some((known, since)) if known.same(&task).await? => *since,
            _ => {
                seen.task = Some((task, now));
                return Ok(false);
            }
        };
        let time = now - since;
        if time <= self.constant("_POLLING_ERROR_TASK_STUCK_TIMEOUT").await? {
            return Ok(false);
        }
        tracing::error!(
            "[{}] Telegram reconnect task wedged for {time:.0}s with no ladder progress; forcing retryable-fatal so \
             the gateway reconnects instead of staying silently deaf.",
            self.name()
        );
        caught(task.call::<Value>("cancel", ()).await).map(drop)?;
        let message =
            format!("Telegram reconnect task wedged for {time:.0}s; forcing gateway reconnect.");
        let fatal = ("telegram_network_error", message);
        near.call_named::<()>("_set_fatal_error", fatal, json!({"retryable": true}))
            .await?;
        near.call::<()>("_handoff_polling_fatal_error", ()).await?;
        Ok(true)
    }

    /// Whether another part cares for the connection now, or whether it needs no care.
    async fn is_cared_for(&self) -> Done<bool> {
        let is_off = ["_webhook_mode", IS_STOPPING, "has_fatal_error"]
            .iter()
            .any(|name| self.is(name, false));
        Ok(is_off || self.it.call::<Truth>("_recovery_in_flight", ()).await?.0)
    }

    async fn report_stall(&self, text: String, reason: &str) -> Done<()> {
        let error = HermesError::new(STALL, text);
        self.it
            .call_named(
                "_schedule_polling_recovery",
                [error],
                json!({"reason": reason}),
            )
            .await
    }

    /// Finds a library that gets updates and does not give them to the adapter.
    async fn check_handling(&self) -> Done<()> {
        if self.is_cared_for().await? {
            return Ok(());
        }
        let count = |name: &str| self.setting::<i64>(name).unwrap_or_default();
        let (received, handled) = (
            count("_updates_received_total"),
            count("_updates_dispatched_total"),
        );
        if received <= handled || handled != count(HANDLED_BEFORE) {
            return change(
                &self.it,
                [
                    (HANDLED_BEFORE, handled.into()),
                    (LOOKS_WITHOUT_CHANGE, 0.into()),
                ],
            )
            .await;
        }
        let most: i64 = self.outside(MOST_LOOKS).ok_or_else(for_python)?;
        let looks = count(LOOKS_WITHOUT_CHANGE) + 1;
        if looks > most {
            return Ok(()); // the watch told it before
        }
        self.it.set(LOOKS_WITHOUT_CHANGE, looks).await?;
        if looks < most {
            return Ok(());
        }
        let (left, round) = (received - handled, count(ROUND));
        let text = format!(
            "ingress healthy but deaf: PTB dispatcher made no progress for {most} heartbeats with {left} update(s) \
             fetched but not dispatched ({received} received, {handled} dispatched, generation {round})"
        );
        self.report_stall(text, "ingress dispatch stall watchdog")
            .await
    }

    /// Finds calls for messages that get no answer. Telegram answers after 50 seconds at the latest.
    async fn check_answers(&self) -> Done<()> {
        if self.is_cared_for().await? {
            return Ok(());
        }
        let time = |name: &str| self.setting::<Option<f64>>(name).flatten();
        let Some(last) = time(LAST_NEWS).or_else(|| time(ROUND_START)) else {
            return Ok(());
        };
        let need = |name: &str| self.outside::<f64>(name).ok_or_else(for_python);
        let waited = need(NOW)? - last;
        if waited <= need(":_POLLING_STALL_TIMEOUT")? {
            return Ok(());
        }
        let round: i64 = self.setting(ROUND).unwrap_or_default();
        let text = format!(
            "getUpdates made no progress for {waited:.0}s (generation {round}; polling stall watchdog)"
        );
        self.report_stall(text, "polling stall watchdog").await
    }

    /// Finds messages that wait at Telegram while the library seems to work, or a library that stopped. `true` means a
    /// first sign. The second one starts the calls again.
    async fn check_waiting(&self, bot: &Live<'a>, limit: &Value) -> Done<bool> {
        let (near, own) = (&self.it, self.name());
        if self
            .states([IS_STOPPING, "_webhook_mode"])
            .await?
            .contains(&true)
        {
            return Ok(false);
        }
        if near.call::<Truth>("_recovery_in_flight", ()).await?.0 {
            near.set(STOPPED, 0).await?;
            return Ok(false);
        }
        let Some(library) = near.child("_app.updater").await? else {
            near.set(WAITING, 0).await?;
            return Ok(false);
        };
        let again = async |log: &str, reason: &str| {
            near.call::<()>("_escalate_stuck_consumer", (log, reason))
                .await
                .map(|()| false)
        };
        if !library
            .known_field::<Truth>("running")
            .await?
            .is_some_and(|is_on| is_on.0)
        {
            let signs = near.field::<i64>(STOPPED).await? + 1;
            tracing::warn!(
                "[{own}] Telegram polling heartbeat: updater stopped while in polling mode (stuck probe {signs}/2)"
            );
            change(
                near,
                [
                    (WAITING, 0.into()),
                    (STOPPED, if signs < 2 { signs } else { 0 }.into()),
                ],
            )
            .await?;
            if signs < 2 {
                return Ok(true);
            }
            let log = "[%s] Telegram updater is not running (long-poll task gone); triggering polling restart";
            return again(log, "Telegram updater stopped while in polling mode").await;
        }
        near.set(STOPPED, 0).await?;
        if !can_call(bot, "get_webhook_info").await? {
            return Ok(false);
        }
        let ask = bot.later("get_webhook_info", ()).await?;
        let wait = near.other(&format!("{ADAPTER}:asyncio.wait_for"));
        let state = match caught(wait.make("", (ask, limit)).await)? {
            Ok(state) => state,
            // The call for the name of the bot finds this fault.
            Err(error)
                if is_a(near, &error, &["builtins:TimeoutError", "builtins:OSError"]).await? =>
            {
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        let left = match &state {
            Some(state) => state
                .known_field::<Value>("pending_update_count")
                .await?
                .unwrap_or_default(),
            None => Value::Null,
        };
        let left = match whole_number(&left) {
            Some(left) => left,
            None if is_true(&left) => near.function("builtins:int", [left]).await?,
            None => 0,
        };
        if left <= 0 {
            near.set(WAITING, 0).await?;
            return Ok(false);
        }
        let signs = near.field::<i64>(WAITING).await? + 1;
        tracing::warn!(
            "[{own}] Telegram polling heartbeat: {left} update(s) queued but not consumed (stuck probe {signs}/2)"
        );
        near.set(WAITING, if signs < 2 { signs } else { 0 }).await?;
        if signs < 2 {
            return Ok(true);
        }
        let log = "[%s] getUpdates consumer appears wedged (queue not draining); triggering polling restart";
        again(
            log,
            "getUpdates consumer wedged: pending updates not draining",
        )
        .await
    }

    /// Asks for the name of the bot when the last answer is old. The person can change it at Telegram.
    async fn renew_name(&self, is_forced: bool) -> Done<()> {
        let near = &self.it;
        let Some(bot) = near.child("_bot").await? else {
            return Ok(());
        };
        if !can_call(&bot, "get_me").await?
            || !is_forced && near.call::<Truth>("_bot_identity_is_fresh", ()).await?.0
        {
            return Ok(());
        }
        let limit: Value = near.field("_BOT_IDENTITY_PROBE_TIMEOUT").await?;
        match caught(self.ask_name(&bot, limit).await)? {
            Ok(found) => self.note_name(found.flatten().as_ref()).await,
            Err(error) => {
                let shown = Problem::new(near, error).await?.shown;
                let known: String = near.call("_current_bot_username", ()).await?;
                let known = if known.is_empty() { "unknown" } else { &known };
                tracing::debug!(
                    "[{}] Telegram identity refresh failed (keeping @{known}): {shown}",
                    self.name()
                );
                Ok(())
            }
        }
    }

    /// The same again and again. Only a bot with a webhook needs it, because the watch does not run there.
    async fn keep_name(&self) -> Done<()> {
        loop {
            let work = async {
                self.sleep(&self.it.field(NAME_LIFE).await?).await?;
                if self.is_over().await? {
                    return Ok(false);
                }
                self.it
                    .call_named::<()>("_refresh_bot_identity", (), json!({"force": true}))
                    .await
                    .map(|()| true)
            };
            match work.await {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) if error.is_cancel() => return Ok(()),
                Err(_) => tracing::debug!(
                    "[{}] Telegram identity refresh loop iteration failed",
                    self.name()
                ),
            }
        }
    }

    /// Waits until this adapter or the one that replaced it has a connection.
    async fn wait_for_connection(&self) -> Done<bool> {
        let (near, own) = (&self.it, self.name());
        let is_final = async || {
            near.call::<Truth>("_is_permanent_fatal", ())
                .await
                .map(|is_it| is_it.0)
        };
        if self.has_connection().await? {
            return Ok(true);
        }
        if is_final().await? {
            return Ok(false);
        }
        let [most, step] = read(
            near,
            ["_RECONNECT_WAIT_SECONDS", "_RECONNECT_POLL_INTERVAL"],
        )
        .await?;
        let (most, step) = (most.as_f64().unwrap_or(15.0), step.as_f64().unwrap_or(0.5));
        tracing::info!("[{own}] Not connected — waiting for reconnection (up to {most:.0}s)");
        let mut waited = 0.0;
        while waited < most {
            self.sleep(&step.into()).await?;
            waited += step;
            if is_final().await? {
                return Ok(false);
            }
            if self.has_connection().await? {
                tracing::info!("[{own}] Reconnected after {waited:.1}s");
                return Ok(true);
            }
        }
        tracing::warn!("[{own}] Still not connected after {most:.0}s");
        Ok(false)
    }

    async fn has_connection(&self) -> Done<bool> {
        let near = &self.it;
        let has_bot = near
            .known_field::<Truth>("_bot")
            .await?
            .is_some_and(|bot| bot.0);
        Ok(has_bot
            || near
                .make("_replacement_telegram_adapter", ())
                .await?
                .is_some())
    }

    /// The adapter that took the place of this one, in the same profile. Another profile must never get its messages.
    async fn replacement(&self) -> Done<Option<Live<'a>>> {
        let near = &self.it;
        let Some(find) = near.child("gateway_runner._adapters_for_profile").await? else {
            return Ok(None);
        };
        let [profile] = read(near, ["_owner_profile"]).await?;
        let Some(all) = find.make("", [profile]).await? else {
            return Ok(None);
        };
        let live = all.later("get", [near.child("platform").await?]).await?;
        let Some(live) = live else {
            return Ok(None);
        };
        let has_bot = live
            .known_field::<Truth>("_bot")
            .await?
            .is_some_and(|bot| bot.0);
        Ok((has_bot && !live.same(near).await?).then_some(live))
    }
}

async fn can_call(object: &Live<'_>, method: &str) -> Done<bool> {
    match object.child(method).await? {
        Some(method) => method.function("builtins:callable", [&method]).await,
        None => Ok(false),
    }
}

const MOST_LOOKS: &str = ":_INGRESS_DISPATCH_STALL_HEARTBEATS";

/// Asks for the name of the bot in the background, because a message names other bots and not this one. The person can
/// have given the bot a new name.
async fn ask_name_again(adapter: &Live<'_>) -> Done<()> {
    if is_running(adapter.child(NAMES).await?.as_ref()).await?
        || adapter.call::<Truth>("_bot_identity_is_fresh", ()).await?.0
        || event_loop(adapter).await.is_err()
    {
        return Ok(());
    }
    let work = adapter.later("_refresh_bot_identity", ()).await?;
    let task = start(adapter, work).await?;
    adapter.set(NAMES, &task).await?;
    if let Some(running) = adapter.child("_background_tasks").await?
        && running.is_one_of(&["builtins:set"]).await?
    {
        keep(adapter, &task).await?;
    }
    Ok(())
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._polling_heartbeat_loop",
        &["name"],
        |call| async { Adapter::of(call).watch().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._check_ingress_dispatch_stall",
        &[
            "name",
            "_webhook_mode",
            IS_STOPPING,
            "has_fatal_error",
            "_updates_received_total",
            "_updates_dispatched_total",
            HANDLED_BEFORE,
            LOOKS_WITHOUT_CHANGE,
            ROUND,
            MOST_LOOKS,
        ],
        |call| async { Adapter::of(call).check_handling().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._check_polling_stall",
        &[
            "name",
            "_webhook_mode",
            IS_STOPPING,
            "has_fatal_error",
            LAST_NEWS,
            ROUND_START,
            ROUND,
            NOW,
            ":_POLLING_STALL_TIMEOUT"
        ],
        |call| async { Adapter::of(call).check_answers().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._probe_pending_updates",
        &["name"],
        |call, probe_timeout: Value| async {
            Adapter::of(call)
                .check_waiting(&Live::argument(call, "bot"), &probe_timeout)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._escalate_stuck_consumer",
        &["name", IS_STOPPING],
        |call, log_message: String, reason: String| async {
            let adapter = Adapter::of(call);
            if adapter.is(IS_STOPPING, false) {
                return Ok(());
            }
            tracing::warn!("{}", log_message.replacen("%s", &adapter.name(), 1));
            let near = &adapter.it;
            let error = HermesError::new("builtins:RuntimeError", reason);
            let work = near.later("_handle_polling_network_error", [error]).await?;
            near.set(RECOVERY, start(near, work).await?).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bot_identity_refresh_loop",
        &["name"],
        |call| async { Adapter::of(call).keep_name().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._schedule_bot_identity_recheck",
        |call| async { ask_name_again(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._refresh_bot_identity",
        &["name"],
        |call, force: Truth| async { Adapter::of(call).renew_name(force.0).await }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bot_identity_is_fresh",
        &[NAME_TIME, NAME_LIFE, NOW],
        |call| {
            let time: Option<f64> = call.need(NAME_TIME).flatten();
            let (now, life): (f64, f64) = (call.need(NOW)?, call.need(NAME_LIFE)?);
            time.is_some_and(|time| now - time < life)
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_replacement:TelegramReplacementMixin._replacement_telegram_adapter",
        |call| async { Adapter::of(call).replacement().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_replacement:TelegramReplacementMixin._wait_for_reconnection",
        &["name"],
        |call| async { Adapter::of(call).wait_for_connection().await }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_permanent_fatal",
        &["_fatal_error_code", "_fatal_error_retryable"],
        |call| {
            let code: Value = call.need("_fatal_error_code").unwrap_or_default();
            is_true(&code)
                && !call
                    .need::<Truth>("_fatal_error_retryable")
                    .is_none_or(|can| can.0)
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_drop_delayed_delivery",
        &["_drop_delayed_deliveries"],
        |call| call
            .need::<Truth>("_drop_delayed_deliveries")
            .is_some_and(|drops| drops.0)
    ),
];
