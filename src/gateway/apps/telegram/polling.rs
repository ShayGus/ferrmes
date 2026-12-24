//! The calls that get the messages (`getUpdates`).
//!
//! One round is the time from a start of these calls to the next start. Only a good answer in this round shows that
//! messages come in again. A start alone does not show it. Until then, the adapter counts as not healthy.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    batches::read,
    errors::Problem,
    received::change,
    tasks::{cancel_in, is_running, keep, start, start_named, with_limit},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Object, Truth, Tuple, is_true},
    },
};

/// Whether the adapter stops. `plugins.platforms.telegram.adapter:TelegramAdapter._teardown_started` of Hermes reads
/// this field.
pub(super) const IS_STOPPING: &str = "_polling_teardown_started";
pub(super) const TAKES_NEWS: &str = "_polling_progress_accepting";
pub(super) const IS_BROKEN: &str = "_send_path_degraded";
pub(super) const ROUND: &str = "_polling_generation";
/// It is set after the first good answer of the round.
pub(super) const NEWS: &str = "_polling_progress_event";
/// The task that looks once whether the round works.
pub(super) const CHECK: &str = "_polling_progress_verifier_task";
pub(super) const LAST_NEWS: &str = "_polling_last_progress_monotonic";
pub(super) const ROUND_START: &str = "_polling_generation_started_monotonic";
/// The time since which there was no conflict with another program, and the time of earlier rounds.
const QUIET_SINCE: &str = "_polling_conflict_quiet_since";
const QUIET_BEFORE: &str = "_polling_conflict_quiet_banked";
pub(super) const CONFLICTS: &str = "_polling_conflict_count";
pub(super) const FAULTS: &str = "_polling_network_error_count";
const SWEEP: &str = "_send_path_recovery_task";
const SWEEP_AGAIN: &str = "_send_path_recovery_rerun";

pub(super) const NOW: &str = ":time.monotonic()";
const RECOVERY: &str = "plugins.platforms.telegram.telegram_send_path_recovery";
const POLL_ERROR: &str = "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_once.<locals>._generation_error_callback";
const CHECK_ENDED: &str = "plugins.platforms.telegram.adapter:TelegramAdapter._schedule_polling_progress_verifier.\
                           <locals>._clear_finished_verifier";
const SWEEPS: &str = "plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep.<locals>._sweep";
/// The error of a start while the adapter stops.
pub(super) const ENDED: &str = "plugins.platforms.telegram.adapter:_PollingLifecycleAbort";
/// The error of calls that got no answer for a long time.
pub(super) const STALL: &str = "plugins.platforms.telegram.adapter:_PollingStallError";
/// The seconds until the check asks Telegram for the name of the bot.
const PROBE_LIMIT: f64 = 10.0;

/// The number of the round in the task that makes the calls.
fn round_of_the_task<'a>(near: &Live<'a>) -> Live<'a> {
    near.other(&format!("{ADAPTER}:_POLLING_GENERATION_CONTEXT"))
}

/// How a round starts.
struct Begin<'c, 'a> {
    forgets_old: Value,
    on_error: Option<&'c Live<'a>>,
    /// The library is new here, so a start without an end closes its connections.
    is_new: bool,
    has_check: bool,
}

impl<'a> Adapter<'a> {
    /// Whether these fields are true, with one step of Python.
    pub(super) async fn states<const N: usize>(&self, names: [&str; N]) -> Done<[bool; N]> {
        Ok(read(&self.it, names).await?.map(|value| is_true(&value)))
    }

    pub(super) async fn is_ending(&self) -> Done<bool> {
        let is_it = self.it.known_field::<Truth>(IS_STOPPING).await?;
        Ok(is_it.is_some_and(|is_it| is_it.0))
    }

    pub(super) async fn time(&self) -> Done<f64> {
        self.it
            .function(&format!("{ADAPTER}:time.monotonic"), ())
            .await
    }

    async fn close_round(&self) -> Done<()> {
        change(
            &self.it,
            [(TAKES_NEWS, false.into()), (IS_BROKEN, true.into())],
        )
        .await
    }

    async fn new_round(&self) -> Done<(i64, Live<'a>)> {
        let near = &self.it;
        let event = async || near.other("asyncio:Event").part_of("", ()).await;
        let before: i64 = near.known_field(ROUND).await?.unwrap_or_default();
        if self.is_ending().await? {
            self.close_round().await?;
            if let Some(news) = near.child(NEWS).await? {
                return Ok((before, news));
            }
            let news = event().await?;
            near.set(NEWS, &news).await?;
            return Ok((before, news));
        }
        cancel_in(near, CHECK).await?;
        let (round, news) = (before + 1, event().await?);
        let state = [
            (CHECK, Value::Null),
            (ROUND, round.into()),
            (NEWS, json!(news)),
            (TAKES_NEWS, true.into()),
            (IS_BROKEN, true.into()),
        ];
        change(near, state).await?;
        near.call::<()>("_bank_conflict_quiet_window", ()).await?;
        // The library keeps its queue of updates, so both numbers start again.
        let state = [
            (ROUND_START, self.time().await?.into()),
            (LAST_NEWS, Value::Null),
            ("_updates_received_total", 0.into()),
            ("_updates_dispatched_total", 0.into()),
            ("_ingress_dispatched_seen", 0.into()),
            ("_ingress_stalled_heartbeats", 0.into()),
        ];
        change(near, state).await?;
        Ok((round, news))
    }

    /// Notes a good answer. An answer of an older round does not count.
    async fn note_news(&self, round: &Value) -> Done<bool> {
        let near = &self.it;
        let is_now = self.setting::<Value>(ROUND).as_ref() == Some(round);
        if self.is(IS_STOPPING, false) || !self.is(TAKES_NEWS, false) || !is_now {
            return Ok(false);
        }
        if !near.call::<Truth>(&format!("{NEWS}.is_set"), ()).await?.0 {
            let state = if self.is(FAULTS, false) {
                "recovered"
            } else {
                "confirmed healthy"
            };
            tracing::info!(
                "[{}] Telegram polling {state}: getUpdates progressing (generation {round})",
                self.name()
            );
        }
        near.call::<()>(&format!("{NEWS}.set"), ()).await?;
        let now: f64 = self.outside(NOW).ok_or_else(for_python)?;
        change(near, [(LAST_NEWS, now.into()), (FAULTS, 0.into())]).await?;
        near.call::<()>("_note_conflict_quiet_progress", [now])
            .await?;
        near.function::<()>(&format!("{ADAPTER}:mark_send_path_recovered"), [near])
            .await?;
        Ok(true)
    }

    /// Looks at an answer to `getUpdates`. The library still reads it and gives the errors.
    async fn look_at_answer(
        &self,
        request: &Live<'a>,
        round: &Value,
        status: i64,
        answer: &Live<'a>,
    ) -> Done<()> {
        if round.is_null() || !(200..300).contains(&status) {
            return Ok(());
        }
        let Ok(Some(answer)) = caught(request.make("parse_json_payload", [answer]).await)? else {
            return Ok(());
        };
        let is_good = answer.is_one_of(&["builtins:dict"]).await?
            && answer.call::<Value>("get", ["ok"]).await? == true
            && answer.call::<bool>("__contains__", ["result"]).await?;
        if is_good
            && self
                .it
                .call::<Truth>("_record_polling_progress", [round])
                .await?
                .0
        {
            let updates = answer.make("get", ["result"]).await?;
            self.it
                .call::<()>("_record_updates_received", [updates])
                .await?;
        }
        Ok(())
    }

    /// Starts one round, and gives its number and its event.
    async fn begin(&self, app: &Live<'a>, how: Begin<'_, 'a>) -> Done<(i64, Live<'a>)> {
        let near = &self.it;
        let ended = || HermesError::new(ENDED, "Telegram polling teardown started");
        if self.is_ending().await? {
            return Err(ended());
        }
        let begun = near.part_of("_begin_polling_generation", ()).await?;
        let (round, news) = (
            begun.value::<i64>(0).await?,
            begun.item(1).await?.ok_or_else(for_python)?,
        );
        if !near.field::<Truth>(TAKES_NEWS).await?.0 {
            return Err(ended());
        }
        let known = json!({"self": near, "generation": round, "error_callback": how.on_error});
        let on_error = near.callback(POLL_ERROR, known, &["error"]).await?;
        let place = round_of_the_task(near);
        let before = place.part_of("set", [round]).await?;
        let work = async {
            let named = json!({
                "allowed_updates": Object::name(&format!("{ADAPTER}:Update.ALL_TYPES")),
                "drop_pending_updates": how.forgets_old, "error_callback": on_error,
            });
            let work = app.later_named("updater.start_polling", (), named).await?;
            let close = json!({"on_abandon": how.is_new.then(|| closes(app))});
            with_limit(near, work, "_UPDATER_START_TIMEOUT", close)
                .await
                .map(drop)
        };
        let done = work.await;
        place.call::<()>("reset", [before]).await?;
        done?;
        if self.is_ending().await? {
            self.close_round().await?;
            return Err(ended());
        }
        if how.has_check {
            near.call::<()>("_schedule_polling_progress_verifier", (round, &news))
                .await?;
        }
        Ok((round, news))
    }

    /// Starts the task that looks later whether the round works.
    async fn check_later(&self, round: &Value, news: &Live<'a>) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? {
            return self.close_round().await;
        }
        cancel_in(near, CHECK).await?;
        let check = near
            .later("_verify_polling_after_reconnect", (round, news))
            .await?;
        let check = start(near, check).await?;
        near.set(CHECK, &check).await?;
        near.call::<()>("_background_tasks.add", [&check]).await?;
        let end = near
            .callback(CHECK_ENDED, json!({"self": near}), &["finished"])
            .await?;
        check.call("add_done_callback", [end]).await
    }

    /// Whether the round needs no check any more: it works, or another one began.
    async fn is_old(&self, round: &Value, news: &Live<'a>) -> Done<bool> {
        let names = [IS_STOPPING, "has_fatal_error", TAKES_NEWS, ROUND];
        let [is_ending, is_dead, takes_news, now] = read(&self.it, names).await?;
        if is_true(&is_ending) || is_true(&is_dead) || !is_true(&takes_news) || now != *round {
            return Ok(true);
        }
        if news.call::<Truth>("is_set", ()).await?.0 {
            return Ok(true);
        }
        match self.it.child(NEWS).await? {
            Some(now) => now.same(news).await.map(|is_same| !is_same),
            None => Ok(true),
        }
    }

    /// Waits for the first good answer of the round. Without one, a call for the name of the bot shows what is wrong.
    /// A good answer to that call does not make the round healthy.
    async fn check_round(&self, round: Value, news: Option<Live<'a>>) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? {
            return Ok(());
        }
        let round = if round.is_null() {
            near.field(ROUND).await?
        } else {
            round
        };
        let news = match news {
            Some(news) => news,
            None => near.part(NEWS).await?,
        };
        let wait = near.other(&format!("{ADAPTER}:asyncio.wait_for"));
        let limit =
            json!({"timeout": Object::name(&format!("{ADAPTER}:_POLLING_PROGRESS_TIMEOUT"))});
        let waited = wait
            .call_named::<Value>("", [news.later("wait", ()).await?], limit)
            .await;
        if let Err(error) = caught(waited)?
            && !is_a(near, &error, &["builtins:TimeoutError"]).await?
        {
            return Err(error);
        }
        if self.is_old(&round, &news).await? {
            return Ok(());
        }
        let own = self.name();
        let recover = async |error: HermesError, reason: &str| {
            near.call_named::<()>(
                "_schedule_polling_recovery",
                [error],
                json!({"reason": reason}),
            )
            .await
        };
        let app = near.child("_app").await?;
        let is_on = match &app {
            Some(app) => app
                .known_field::<Truth>("updater.running")
                .await?
                .is_some_and(|is_on| is_on.0),
            None => false,
        };
        let (Some(app), true) = (app, is_on) else {
            tracing::warn!("[{own}] Updater made no getUpdates progress and is not running");
            let error = "Updater not running after polling progress deadline";
            let error = HermesError::new("builtins:RuntimeError", error);
            return recover(error, "polling progress verifier: updater not running").await;
        };
        let probe = async {
            let ask = app.later("bot.get_me", ()).await?;
            wait.call::<()>("", (ask, PROBE_LIMIT)).await
        };
        let error = match caught(probe.await)? {
            Ok(()) => None,
            Err(error) => Some(Problem::new(near, error).await?),
        };
        if self.is_old(&round, &news).await? {
            return Ok(());
        }
        let Some(problem) = error else {
            let error = HermesError::new(
                STALL,
                "getUpdates made no progress before verifier deadline",
            );
            let reason = "polling progress verifier: general path healthy but getUpdates stalled";
            return recover(error, reason).await;
        };
        let shown = problem.safe_text().await;
        if !problem.is_network().await {
            tracing::warn!(
                "[{own}] Polling progress verifier hit a non-connectivity error (not retrying): {shown}"
            );
            return Ok(());
        }
        tracing::warn!("[{own}] Polling progress verifier connectivity probe failed: {shown}");
        recover(
            problem.error,
            "polling progress verifier connectivity failure",
        )
        .await
    }

    /// Adds the healthy time of the last round to the quiet time. The time without a connection does not count.
    async fn end_quiet_time(&self) -> Done<()> {
        let [since, last, before] = [QUIET_SINCE, LAST_NEWS, QUIET_BEFORE]
            .map(|name| self.setting::<Option<f64>>(name).flatten());
        if let (Some(since), Some(last)) = (since, last) {
            self.it
                .set(QUIET_BEFORE, before.unwrap_or_default() + last - since)
                .await?;
        }
        self.it.set(QUIET_SINCE, None::<()>).await
    }

    /// After enough quiet time, the next conflict counts as the first one.
    async fn note_quiet_time(&self, now: f64) -> Done<()> {
        if !self.is(CONFLICTS, false) {
            return Ok(());
        }
        let Some(since) = self.setting::<Option<f64>>(QUIET_SINCE).flatten() else {
            return self.it.set(QUIET_SINCE, now).await;
        };
        let before: f64 = self.setting(QUIET_BEFORE).ok_or_else(for_python)?;
        let limit = self
            .it
            .other(&format!("{ADAPTER}:_POLLING_CONFLICT_QUIET_PERIOD"));
        if before + now - since >= limit.field::<f64>("").await? {
            change(
                &self.it,
                [
                    (CONFLICTS, 0.into()),
                    (QUIET_SINCE, Value::Null),
                    (QUIET_BEFORE, 0.0.into()),
                ],
            )
            .await?;
        }
        Ok(())
    }

    /// The first good answer after a fault. The adapter is healthy again, and it sends the answers that had to wait.
    async fn is_back(&self) -> Done<()> {
        let near = &self.it;
        if !near.field::<Truth>(IS_BROKEN).await?.0 {
            return Ok(());
        }
        near.set(IS_BROKEN, false).await?;
        let [is_on, is_dead] = self.states(["_running", "has_fatal_error"]).await?;
        if !is_on || is_dead {
            return Ok(());
        }
        let named =
            json!({"platform_state": "connected", "error_code": null, "error_message": null});
        near.call_named::<()>("_write_runtime_status_safe", ["connected"], named)
            .await?;
        near.function::<()>(&format!("{RECOVERY}:_schedule_recovery_sweep"), [near])
            .await?;
        if let Some(replay) = near
            .child("gateway_runner._schedule_restart_notice_replay")
            .await?
            && near.function("builtins:callable", [&replay]).await?
        {
            replay.call::<()>("", ()).await?;
        }
        Ok(())
    }

    /// Sends the answers again that this adapter refused. Only one task does this at a time.
    async fn sweep_later(&self) -> Done<()> {
        let near = &self.it;
        let send = near
            .child("gateway_runner._redeliver_failed_obligations_for_platform")
            .await?;
        let Some(send) = send else {
            return Ok(());
        };
        if !near.function::<bool>("builtins:callable", [&send]).await? {
            return Ok(());
        }
        let is_on = is_running(near.child(SWEEP).await?.as_ref()).await?;
        near.set(SWEEP_AGAIN, is_on).await?;
        if is_on {
            return Ok(());
        }
        let known = json!({"adapter": near, "redeliver": send});
        let sweep = near
            .callback(SWEEPS, known, &[])
            .await?
            .ok_or_else(for_python)?;
        let own = self.shown(&near.field("name").await?).await?;
        let named = json!({"name": format!("telegram-send-path-recovery:{own}")});
        let task = start_named(near, sweep.later("", ()).await?, named).await?;
        near.set(SWEEP, &task).await?;
        keep(near, &task).await
    }

    async fn sweep(&self, send: &Live<'a>) -> Done<()> {
        let near = &self.it;
        loop {
            // An answer that failed just before can still be on its way into the ledger.
            let pause = Object::name(&format!("{RECOVERY}:_SWEEP_SETTLE_SECONDS"));
            near.function::<()>(&format!("{RECOVERY}:asyncio.sleep"), [pause])
                .await?;
            near.set(SWEEP_AGAIN, false).await?;
            let [is_broken, is_on] = self.states(["send_path_degraded", "_running"]).await?;
            if is_broken || !is_on {
                return Ok(());
            }
            let [profile] = read(near, ["_owner_profile"]).await?;
            let count: Value = send
                .call_named(
                    "",
                    [near.part("platform").await?],
                    json!({"profile": profile}),
                )
                .await?;
            if is_true(&count) {
                let own = self.shown(&near.field("name").await?).await?;
                tracing::info!(
                    "[{own}] Redelivered {count} final(s) refused while the send path was degraded"
                );
            }
            if !near.field::<Truth>(SWEEP_AGAIN).await?.0 {
                return Ok(());
            }
        }
    }
}

/// Closes the connections of a bot whose start has no end. Its own stop does nothing then, so each connection closes
/// alone.
async fn close_unfinished(app: Live<'_>) -> Done<()> {
    if caught(app.call::<Value>("shutdown", ()).await)?.is_err() {
        tracing::debug!("Abandoned Telegram app.shutdown() failed");
    }
    let Some(ways) = app.child("bot").await? else {
        return Ok(());
    };
    let Some(ways) = ways.child("_request").await? else {
        return Ok(());
    };
    for index in 0..ways.length().await? {
        let Some(way) = ways.item(index).await? else {
            continue;
        };
        if let Some(close) = way.child("shutdown").await?
            && caught(close.call::<Value>("", ()).await)?.is_err()
        {
            tracing::debug!("Abandoned Telegram request shutdown failed");
        }
    }
    Ok(())
}

/// The same as a function of Python.
pub(super) fn closes(app: &Live<'_>) -> Value {
    let close = Object::name(&format!("{ADAPTER}:_shutdown_abandoned_app"));
    json!({(NEW.as_str()): "functools:partial", "args": [close, app], "named": {}})
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:_shutdown_abandoned_app",
        |call| async {
            match Live::optional(call, "app") {
                Some(app) => close_unfinished(app).await,
                None => Ok(()),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._fence_polling",
        |call| async { Adapter::of(call).close_round().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._begin_polling_generation",
        |call| async {
            let (round, news) = Adapter::of(call).new_round().await?;
            Ok::<_, HermesError>(json!({"$tuple": [round, news]}))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_polling_progress",
        &["name", IS_STOPPING, TAKES_NEWS, ROUND, FAULTS, NOW],
        |call, generation: Value| async { Adapter::of(call).note_news(&generation).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._observe_polling_request_result",
        |call, generation: Value, result: Tuple<(i64, Value)>| async {
            let answer = Live::argument(call, "result")
                .item(1)
                .await?
                .ok_or_else(for_python)?;
            let request = Live::argument(call, "request");
            Adapter::of(call)
                .look_at_answer(&request, &generation, result.items.0, &answer)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_updates_received",
        &["_updates_received_total"],
        |call, result: Value| async {
            let adapter = Adapter::of(call);
            let new = result.as_array().map_or(0, Vec::len);
            if new > 0 {
                let before: u64 = adapter
                    .setting("_updates_received_total")
                    .ok_or_else(for_python)?;
                adapter
                    .it
                    .set("_updates_received_total", before + new as u64)
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_once",
        |call,
         drop_pending_updates: Value,
         abandon_app_on_timeout: Truth,
         schedule_verifier: Truth| async {
            let on_error = Live::optional(call, "error_callback");
            let how = Begin {
                forgets_old: drop_pending_updates,
                on_error: on_error.as_ref(),
                is_new: abandon_app_on_timeout.0,
                has_check: schedule_verifier.0,
            };
            let (round, news) = Adapter::of(call)
                .begin(&Live::argument(call, "app"), how)
                .await?;
            Ok::<_, HermesError>(json!({"$tuple": [round, news]}))
        }
    ),
    inner!(POLL_ERROR, |call, generation: Value| async {
        // An error of an older round does not count.
        let adapter = Adapter::of(call);
        let [is_ending, round] = read(&adapter.it, [IS_STOPPING, ROUND]).await?;
        let Some(tell) = Live::optional(call, "error_callback") else {
            return Ok(());
        };
        if is_true(&is_ending) || round != generation {
            return Ok(());
        }
        let place = round_of_the_task(&adapter.it);
        let before = place.part_of("set", [None::<()>]).await?;
        let told = tell.call::<()>("", [Live::argument(call, "error")]).await;
        place.call::<()>("reset", [before]).await?;
        told
    }),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._schedule_polling_progress_verifier",
        |call, generation: Value| async {
            Adapter::of(call)
                .check_later(&generation, &Live::argument(call, "progress"))
                .await
        }
    ),
    inner!(CHECK_ENDED, |call| async {
        let near = Live::argument(call, "self");
        let task = Live::argument(call, "finished");
        near.call::<()>("_background_tasks.discard", [&task])
            .await?;
        if let Some(now) = near.child(CHECK).await?
            && now.same(&task).await?
        {
            near.set(CHECK, None::<()>).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._verifier_stale",
        |call, generation: Value| async {
            Adapter::of(call)
                .is_old(&generation, &Live::argument(call, "progress"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._verify_polling_after_reconnect",
        &["name"],
        |call, generation: Value| async {
            Adapter::of(call)
                .check_round(generation, Live::optional(call, "progress"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._bank_conflict_quiet_window",
        &[QUIET_SINCE, QUIET_BEFORE, LAST_NEWS],
        |call| async { Adapter::of(call).end_quiet_time().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._note_conflict_quiet_progress",
        &[QUIET_SINCE, QUIET_BEFORE, CONFLICTS],
        |call, now: f64| async { Adapter::of(call).note_quiet_time(now).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_path_recovery:mark_send_path_recovered",
        |call| async { Adapter::given(call).is_back().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep",
        |call| async { Adapter::given(call).sweep_later().await }
    ),
    flow!(SWEEPS, |call| async {
        Adapter::given(call)
            .sweep(&Live::argument(call, "redeliver"))
            .await
    }),
    flow!(
        "plugins.platforms.telegram.telegram_send_path_recovery:TelegramSendPathRecoveryMixin.\
         _finalize_delivery_obligation",
        &[
            ".delivery_adapter._running",
            ".delivery_adapter.send_path_degraded",
            ".result.error",
            ".result.success"
        ],
        |call, obligation_id: Value| async {
            let given = |name: &str| Live::argument(call, name);
            let (near, adapter) = (given("self"), given("delivery_adapter"));
            let all = near
                .other("gateway.platforms.base:BasePlatformAdapter._finalize_delivery_obligation");
            all.call::<Value>(
                "",
                (
                    &near,
                    obligation_id,
                    given("result"),
                    given("event"),
                    &adapter,
                ),
            )
            .await?;
            let is = |name: &str| call.need::<Truth>(name).is_some_and(|value| value.0);
            let is_late = !is(".result.success")
                && call
                    .need::<Value>(".result.error")
                    .is_some_and(|error| error == "send_path_degraded");
            // The adapter can be healthy since the refusal, and no other sweep comes then.
            if is_late
                && adapter.is_one_of(&["plugins.platforms.telegram.telegram_send_path_recovery:TelegramSendPathRecoveryMixin"]).await?
            {
                let [is_broken, is_on] = read(&adapter, ["send_path_degraded", "_running"]).await?;
                if !is_true(&is_broken) && is_true(&is_on) {
                    near.function::<()>(&format!("{RECOVERY}:_schedule_recovery_sweep"), [&adapter]).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    ),
];
