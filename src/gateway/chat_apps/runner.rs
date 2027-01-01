//! Starts the bot, connects it again after a failure and stops it, as the gateway of Hermes does.
//!
//! The log lines and the texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{
            AtomicBool, AtomicU64,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    time::Duration,
};

use chrono::{TimeDelta, Utc};
use ferrmes_channels::{ConnectError, FileCache};
use ferrmes_yaml::Yaml;
use futures_util::future::join_all;
use tokio::{
    sync::Notify,
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};
use tokio_util::{
    sync::CancellationToken,
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};
use tracing::{debug, error, info, warn};

use super::{
    access::Access,
    app::App,
    chats::{self, Place},
    config::StartGate,
    connection::Connection,
    desk::Desk,
    ledger,
    live::LiveProfile,
    platform_changes::Changes,
    port::Port,
    queue, resume,
    waiting::Waiter,
};
use crate::gateway::{
    BotEnd, Gateway, Manner,
    ownership::{PlatformChange, Retrying},
    plugins::live_settings,
    privacy,
    session::scope_in,
    takeover,
};

const RUN: &str = "gateway.run";
const CHANGES: &str = "gateway.run_platform_reconcile";
const DEGRADED: &str = "connected but not yet confirmed active; recovering in background";
const TIME_TO_DISCONNECT: Duration = Duration::from_secs(5);
/// The first look at the queue, and the time between two looks.
const PAUSE: Duration = Duration::from_secs(10);
const FIRST_RETRY: Duration = Duration::from_secs(30);
const LONGEST_RETRY: Duration = Duration::from_secs(300);
/// The time between two looks at the turns that a connection waits for.
const BETWEEN_TURNS: Duration = Duration::from_millis(500);
/// The pauses while another program reads the messages of the same bot.
const CONTENTION_PAUSES: [u64; 3] = [120, 300, 600];
const CONTENTION_EPISODE: Duration = Duration::from_mins(30);
const HELD_ELSEWHERE: &str = "token_in_use_elsewhere";
/// The exit code of a mistake that a new start does not repair.
pub(in crate::gateway) const WRONG_SETTINGS: u8 = 78;

/// The bot of this profile in one chat app, from the start of the gateway to its end.
pub(in crate::gateway) struct Bot {
    pub(super) live: Arc<LiveProfile>,
    pub(super) access: Arc<Access>,
    pub(super) desk: Desk,
    pub(super) changes: Changes,
    /// `--sessions-only`: no chat app runs.
    is_only_for_chats: bool,
    /// Whether this gateway ends another one that uses the same bot.
    can_take_over: bool,
    slot: Mutex<Slot>,
    /// Each connection has its own number, so a late message of an old one changes nothing.
    numbers: AtomicU64,
    has_queue: Notify,
    redelivery: Mutex<Option<ledger::RedeliverySlot>>,
    redelivery_cancel: CancellationToken,
    resume_claims: Mutex<resume::ResumeClaims>,
    startup_restore_in_progress: AtomicBool,
    lost_turn_notices: TaskTracker,
    tasks: TaskTracker,
}

#[derive(Default)]
struct Slot {
    adapter: Option<Adapter>,
    /// When the last connection became the one of the gateway.
    connected_since: Option<Instant>,
    queued: Option<Queued>,
    /// How often another program took the messages, and when that was the last time.
    contention: Option<(usize, Instant)>,
    /// The bot stopped. A connection that comes later has no owner who would end it.
    has_stopped: bool,
}

#[derive(Clone)]
struct Adapter {
    number: u64,
    channel: Arc<Connection>,
    port: Arc<Port>,
}

impl Slot {
    /// The place in the queue that has this number.
    fn queued(&mut self, number: u64) -> Option<&mut Queued> {
        self.queued
            .as_mut()
            .filter(|queued| queued.number == number)
    }
}

/// A bot that waits for its next try.
struct Queued {
    /// A try that began for an older place in the queue changes nothing any more.
    number: u64,
    attempts: u32,
    next_retry: Instant,
    since: Instant,
    is_flagged: bool,
    predecessor: Adapter,
}

/// Why a connection did not become the one of the gateway.
enum Unpublished {
    Stopped,
    /// Its place in the queue is gone.
    Superseded,
}

/// A failed try. The text goes into the state file and into the log.
struct Failure {
    code: Option<&'static str>,
    text: String,
    is_retryable: bool,
    /// The channel said nothing about the reason, as an exception in Hermes.
    is_unexpected: bool,
    holds_our_lock: bool,
}

impl Failure {
    fn of(error: &ConnectError) -> Self {
        let (code, is_retryable) = match error {
            ConnectError::Fatal {
                code, is_retryable, ..
            } => (Some(*code), *is_retryable),
            ConnectError::Connection(_) | ConnectError::Listen(_) | ConnectError::WebClient(_) => {
                (None, true)
            }
        };
        Self {
            code,
            text: error.to_string(),
            is_retryable,
            is_unexpected: code.is_none(),
            holds_our_lock: error.is_lock_of_our_home(),
        }
    }

    fn timed_out(app: &str, limit: Duration) -> Self {
        Self {
            code: None,
            text: format!("{app} connect timed out after {}s", limit.as_secs_f64()),
            is_retryable: true,
            is_unexpected: true,
            holds_our_lock: false,
        }
    }

    /// Whether another gateway owns the token (`is_global_startup_conflict`).
    fn is_conflict(&self) -> bool {
        self.code
            .is_some_and(|code| code == "lock_conflict" || code.ends_with("_lock"))
    }

    /// Whether the other gateway serves another home.
    fn is_foreign_conflict(&self) -> bool {
        self.is_conflict() && !self.holds_our_lock
    }

    fn change(&self) -> PlatformChange<'_> {
        PlatformChange {
            state: if self.is_retryable {
                "retrying"
            } else {
                "fatal"
            },
            error: Some((self.code, Some(&self.text))),
            ..PlatformChange::default()
        }
    }
}

impl Bot {
    /// `None`: the settings of the chat app cannot be read. The log says why.
    pub(in crate::gateway) fn new(
        app: &'static dyn App,
        home: &Path,
        manner: Manner,
    ) -> Option<Arc<Self>> {
        let name = app.name();
        let changes = Changes::since(home);
        let live = match LiveProfile::load(app, home) {
            Ok(live) => Arc::new(live),
            Err(problem) => {
                error!(target: RUN, "✗ {name} error: {}", crate::with_causes(&problem));
                return None;
            }
        };
        let access = match Access::new(Arc::clone(&live)) {
            Ok(access) => Arc::new(access),
            Err(problem) => {
                error!(target: RUN, "✗ {name} error: {}", crate::with_causes(&problem));
                return None;
            }
        };
        Some(Arc::new(Self {
            live,
            access,
            desk: Desk::new(),
            changes,
            is_only_for_chats: manner.is_only_for_chats,
            can_take_over: manner.replaces,
            slot: Mutex::default(),
            numbers: AtomicU64::new(1),
            has_queue: Notify::new(),
            redelivery: Mutex::default(),
            redelivery_cancel: CancellationToken::new(),
            resume_claims: Mutex::default(),
            startup_restore_in_progress: AtomicBool::new(false),
            lost_turn_notices: TaskTracker::new(),
            tasks: TaskTracker::new(),
        }))
    }

    /// The name of the chat app.
    pub(in crate::gateway) fn name(&self) -> &'static str {
        self.live.app.name()
    }

    pub(super) fn is_startup_restore_in_progress(&self) -> bool {
        self.startup_restore_in_progress.load(Acquire)
    }

    pub(super) fn claim_resume_interruption(&self, session_key: &str, token: &str) -> bool {
        self.resume_claims
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .claim(session_key, token)
    }

    pub(super) fn check_restart_loop_tripped(&self, home: &Path, yaml: &Yaml) -> bool {
        self.resume_claims
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .check_restart_loop(home, yaml)
    }

    /// Routes of conversations that currently have an active turn.
    pub(in crate::gateway) fn active_routes(&self) -> Vec<String> {
        self.desk
            .talks
            .running()
            .into_iter()
            .map(|(route, _)| route)
            .collect()
    }

    /// True if any conversation currently has a turn opening, working, or delivering.
    pub(in crate::gateway) fn has_in_flight_turns(&self) -> bool {
        self.desk.talks.has_in_flight()
    }

    /// Tracks a best-effort lost-chat-turn notice so shutdown can give it a bounded 5s grace
    /// window before disconnecting the channel.
    pub(super) fn spawn_lost_turn_notice(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.lost_turn_notices.spawn(work);
    }

    /// Persists any in-memory burst-debounced messages (`held` and `behind`) into `session_admissions`
    /// during graceful shutdown so they survive restart.
    pub(in crate::gateway) async fn flush_held_bursts(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        let pending = self.desk.talks.drain_all_held();
        if pending.is_empty() {
            return;
        }
        let scope = scope_in(gateway.home.path());
        let channel = self.channel();
        for (route, events) in pending {
            let place = Place {
                route,
                scope: scope.clone(),
            };
            for event in events {
                if let Err(problem) = queue::admit_message(
                    gateway,
                    self,
                    &place,
                    &event,
                    channel.as_deref(),
                    ferrmes_storage::AdmissionIntent::Queue,
                )
                .await
                {
                    warn!(
                        target: RUN,
                        "Persisting held {} burst message at shutdown failed: {problem}",
                        self.live.app.log_name()
                    );
                }
            }
        }
    }

    /// Puts the commands that no turn took into their chats. Hermes does it at its next start, from the files of
    /// `gateway/shutdown_flush.py`.
    pub(in crate::gateway) async fn save_waiting_commands(&self, gateway: &Arc<Gateway>) {
        let scope = scope_in(gateway.home.path());
        for (route, commands) in self.desk.talks.drain_commands() {
            let place = Place {
                route,
                scope: scope.clone(),
            };
            for command in commands {
                let route = &place.route;
                match chats::append_text(gateway, &place, &command).await {
                    Ok(true) => {}
                    Ok(false) => {
                        warn!(target: RUN, "Cannot recover pending message for {route}: it has no chat");
                    }
                    Err(problem) => {
                        warn!(target: RUN, "Failed to recover pending message for {route}: {problem}");
                    }
                }
            }
        }
    }

    /// Wakes or spawns the deadline-driven delivery-ledger retry worker.
    pub(super) fn schedule_redelivery(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        if self.redelivery_cancel.is_cancelled() || gateway.drain.is_cancelled() {
            return;
        }
        let mut slot = self
            .redelivery
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = slot.as_ref() {
            existing.dirty.store(true, Release);
            existing.wake.notify_one();
            return;
        }
        let wake = Arc::new(Notify::new());
        let dirty = Arc::new(AtomicBool::new(false));
        *slot = Some(ledger::RedeliverySlot {
            wake: Arc::clone(&wake),
            dirty: Arc::clone(&dirty),
        });
        drop(slot);
        let bot = Arc::clone(self);
        let gateway = Arc::clone(gateway);
        let cancel = self.redelivery_cancel.clone();
        self.tasks.spawn(async move {
            ledger::run_redelivery_worker(
                gateway,
                Arc::clone(&bot),
                &bot.redelivery,
                wake,
                dirty,
                cancel,
            )
            .await;
        });
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) const fn is_only_for_chats(&self) -> bool {
        self.is_only_for_chats
    }

    pub(super) fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> JoinHandle<T> {
        self.tasks.spawn(work)
    }

    /// Counts one piece of work until the token is dropped. [`Self::stop`] waits for it.
    pub(super) fn token(&self) -> TaskTrackerToken {
        self.tasks.token()
    }

    /// Whether the bot has a connection or waits for its next try.
    pub(super) fn is_live(&self) -> bool {
        let slot = self.slot();
        slot.adapter.is_some() || slot.queued.is_some()
    }

    /// What a client reads about the bot (`_primary_platform_states`). `None`: no setting speaks of it.
    pub(super) fn state(&self) -> Option<&'static str> {
        let profile = self.live.profile();
        let slot = self.slot();
        profile.is_known.then_some(if slot.adapter.is_some() {
            "connected"
        } else if slot.queued.is_some() {
            "retrying"
        } else if profile.enabled {
            "unavailable"
        } else {
            "disabled"
        })
    }

    /// The connection of now.
    pub(super) fn channel(&self) -> Option<Arc<Connection>> {
        self.slot()
            .adapter
            .as_ref()
            .map(|adapter| Arc::clone(&adapter.channel))
    }

    pub(in crate::gateway) fn connected_since(&self) -> Option<std::time::Instant> {
        let slot = self.slot();
        slot.adapter.as_ref()?;
        slot.connected_since.map(Instant::into_std)
    }

    /// Whether the gateway must not end without work: a message can come at any time.
    pub(in crate::gateway) fn holds_the_gateway(&self) -> bool {
        let slot = self.slot();
        slot.adapter.is_some()
            || slot.queued.is_some()
            || (!self.is_only_for_chats && self.live.profile().enabled)
    }

    /// A time from the environment. `None`: no limit.
    fn limit(&self, name: &str, usual: Duration) -> Option<Duration> {
        limit_of(name, self.live.variable(name), usual)
    }

    /// The variable wins over `gateway.platform_connect_timeout`.
    fn time_to_connect(&self, usual: Duration) -> Option<Duration> {
        const NAME: &str = "HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT";
        let set = self.live.variable(NAME);
        let set = set.filter(|text| !text.trim().is_empty());
        let settings = live_settings().all(self.live.home());
        let in_file = settings
            .get("gateway")
            .and_then(|gateway| gateway.get("platform_connect_timeout"))
            .map(ferrmes_yaml::Yaml::to_text);
        limit_of(NAME, set.or(in_file), usual)
    }

    fn time_to_disconnect(&self) -> Option<Duration> {
        self.limit(
            "HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT",
            TIME_TO_DISCONNECT,
        )
    }

    fn adapter(self: &Arc<Self>, gateway: &Arc<Gateway>) -> Adapter {
        let number = self.numbers.fetch_add(1, Relaxed);
        let port = Arc::new(Port::new(
            number,
            Arc::downgrade(gateway),
            Arc::downgrade(self),
        ));
        let home = gateway.home.path().to_owned();
        let env = Arc::clone(&gateway.reads.env);
        let folders = home.clone();
        let close: ferrmes_channels::CloseFolder = Arc::new(move |folder| {
            privacy::close(&folders, folder, |name| env.get(name));
        });
        let most =
            live_settings().all(&home).to_json()["gateway"]["max_inbound_media_bytes"].as_u64();
        let cache = FileCache::new(home, most, Some(close));
        let gateway: Arc<dyn ferrmes_channels::Gateway> = Arc::clone(&port) as _;
        let channel = self.live.app.channel(&self.live, gateway, cache);
        let channel = Arc::new(Connection::new(channel));
        port.use_channel(&channel);
        Adapter {
            number,
            channel,
            port,
        }
    }

    /// Connects, or ends the try when the gateway stops. `None`: the gateway stops. After a failure, the caller writes
    /// its log line first and then ends the connection, as Hermes does.
    async fn connect(
        &self,
        gateway: &Gateway,
        adapter: &Adapter,
        limit: Option<Duration>,
        is_reconnect: bool,
    ) -> Option<Result<(), Failure>> {
        let connect = adapter.channel.connect(is_reconnect);
        let connect = async {
            match limit {
                None => connect.await.map(drop).map_err(|error| Failure::of(&error)),
                Some(limit) => match timeout(limit, connect).await {
                    Err(_) => Err(Failure::timed_out(self.name(), limit)),
                    Ok(done) => done.map(drop).map_err(|error| Failure::of(&error)),
                },
            }
        };
        let done = tokio::select! {
            () = gateway.drain.cancelled() => None,
            done = connect => Some(done),
        };
        if done.is_none() {
            self.disconnect(adapter, "defensive").await;
        }
        done
    }

    /// Ends a connection that is of no more use.
    async fn disconnect(&self, adapter: &Adapter, what_for: &str) {
        let name = self.name();
        let limit = self.time_to_disconnect();
        if !within(limit, adapter.channel.disconnect()).await {
            let seconds = limit.unwrap_or_default().as_secs_f64();
            warn!(
                target: "gateway.run",
                "Timed out after {seconds:.1}s while disconnecting {name} adapter; continuing shutdown"
            );
            debug!(target: "gateway.run", "The {what_for} disconnect did not end");
        }
    }

    /// Connects the bot if its settings ask for it. Returns the chat apps that are connected, or `None` when the gateway
    /// ends.
    pub(in crate::gateway) async fn start(
        self: &Arc<Self>,
        gateway: &Arc<Gateway>,
    ) -> Option<Vec<&'static str>> {
        // The stop waits for the start, so a connection that comes late does not outlive the gateway.
        let _start = self.tasks.token();
        if gateway.drain.is_cancelled() {
            return None;
        }
        let profile = self.live.profile();
        if profile.start_gate(self.live.app, self.is_only_for_chats) == StartGate::Off {
            warn!(target: RUN, "No messaging platforms enabled.");
            info!(target: RUN, "Gateway will continue running for cron job execution.");
            self.keep_trying(gateway);
            return Some(Vec::new());
        }
        self.changes.note_start(self.live.app, &profile).await;
        self.startup_restore_in_progress.store(true, Release);
        let Some(connected) = self.connect_first(gateway, self.can_take_over).await else {
            self.startup_restore_in_progress.store(false, Release);
            self.desk.finish_restore();
            return None;
        };
        let platforms = match connected {
            Ok(()) => {
                self.run_startup_restore(gateway).await;
                vec![self.name()]
            }
            Err(failed) => {
                self.startup_restore_in_progress.store(false, Release);
                self.desk.finish_restore();
                let (gw, bot) = (Arc::clone(gateway), Arc::clone(self));
                self.tasks.spawn(async move {
                    ledger::cleanup_boot_obligations_disconnected(&gw, &bot).await;
                });
                let (adapter, failure) = *failed;
                self.start_failed(gateway, adapter, failure).await;
                Vec::new()
            }
        };
        if gateway.bot_end.initialized() || gateway.drain.is_cancelled() {
            return None;
        }
        self.keep_trying(gateway);
        Some(platforms)
    }

    /// Tries a lost connection again, from now to the end of the gateway.
    fn keep_trying(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        if !self.is_only_for_chats {
            let (bot, gateway) = (Arc::clone(self), Arc::clone(gateway));
            self.tasks.spawn(async move { bot.watch(&gateway).await });
        }
    }

    /// Connects with the settings of now. `None`: the gateway ends.
    async fn connect_first(
        self: &Arc<Self>,
        gateway: &Arc<Gateway>,
        takes_over: bool,
    ) -> Option<Result<(), Box<(Adapter, Failure)>>> {
        let name = self.name();
        if gateway.drain.is_cancelled() {
            return None;
        }
        info!(target: RUN, "Connecting to {name}...");
        {
            let (bot, gateway) = (Arc::clone(self), Arc::clone(gateway));
            self.tasks
                .spawn(async move { Box::pin(Desk::work(&gateway, &bot)).await });
        }
        self.write_state(
            gateway,
            &PlatformChange {
                state: "connecting",
                error: Some((None, None)),
                ..PlatformChange::default()
            },
        );
        let adapter = self.adapter(gateway);
        if takes_over {
            let ours = gateway.home.id().clone();
            adapter
                .channel
                .allow_takeover(Box::new(move |owner| takeover::end_holder(owner, &ours)));
        }
        let (usual, _) = self.live.app.times_to_connect();
        let limit = self.time_to_connect(usual);
        if let Err(failure) = self.connect(gateway, &adapter, limit, false).await? {
            return Some(Err(Box::new((adapter, failure))));
        }
        let Ok(is_degraded) = self.publish(gateway, &adapter, None) else {
            self.disconnect(&adapter, "defensive").await;
            return None;
        };
        info!(target: RUN, "✓ {name} connected{}", if is_degraded { " (degraded)" } else { "" });
        Some(Ok(()))
    }

    /// Ends the connection because its settings changed (`_retire_primary_platform`).
    pub(super) async fn retire(&self, gateway: &Gateway) {
        let name = self.name();
        let adapter = {
            let mut slot = self.slot();
            slot.queued = None;
            slot.adapter.clone()
        };
        let Some(adapter) = adapter else {
            return;
        };
        self.wait_for_turns(gateway).await;
        // It can have failed for good in the meantime.
        self.slot()
            .adapter
            .take_if(|current| current.number == adapter.number);
        let began = Instant::now();
        let limit = self.time_to_disconnect();
        let end_waiters = async {
            adapter.channel.waiters.end().await;
            let marked = self.desk.talks.marked_by(&adapter.channel);
            join_all(marked.iter().map(Waiter::end)).await;
            // Nobody waits any more for more of these messages.
            drop(self.desk.talks.drain_all_held());
        };
        if !within(limit, end_waiters).await {
            warn!(
                target: RUN,
                "✗ {name} background-task cancel timed out after {:.1}s - forcing continue",
                limit.unwrap_or_default().as_secs_f64()
            );
        }
        self.tear_down(&adapter, began, limit).await;
        self.write_state(
            gateway,
            &PlatformChange {
                state: "disabled",
                error: Some((None, None)),
                ..PlatformChange::default()
            },
        );
    }

    /// Gives the turns their time to end (`_await_adapter_turns`).
    async fn wait_for_turns(&self, gateway: &Gateway) {
        let name = self.name();
        let end = Instant::now().checked_add(self.live.drain_time());
        let turns = self.desk.talks.with_a_session();
        if turns > 0 {
            info!(
                target: CHANGES,
                "Platform reconcile: {name} waits for {turns} in-flight turn(s) before it goes down"
            );
        }
        // Hermes can look between the end of a turn and its answer, or between two turns, and then the answer is lost.
        // Here the connection stays until no conversation has a turn.
        let mut are_there = turns > 0;
        while are_there
            && end.is_none_or(|end| Instant::now() < end)
            && !gateway.drain.is_cancelled()
        {
            sleep(BETWEEN_TURNS).await;
            are_there = self.desk.talks.has_in_flight();
        }
    }

    /// Connects in a gateway that runs (`_hot_start_primary_platforms`). Nothing that an older connection left behind
    /// goes on here, and no other gateway ends for it.
    pub(super) async fn start_again(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        if let Some(Err(failed)) = self.connect_first(gateway, false).await {
            let (adapter, failure) = *failed;
            self.first_try_failed(gateway, adapter, failure).await;
        }
    }

    /// Runs the ordered boot restore sequence (matching Hermes `run_startup.py`) while live
    /// inbound messages stay queued in `Desk`:
    /// 1. Wait for `topics::prepare` and `chats::restore`.
    /// 2. Inline claim of boot delivery obligations (clears `resume_pending` on those sessions).
    /// 3. Spawn boot obligation redelivery and schedule fresh authorized `resume_pending` turns.
    /// 4. Bounded wait (default 30s), then open the inbound gate, drain queued inbound, and run
    ///    canonical `session_admissions` recovery.
    async fn run_startup_restore(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        self.desk.wait_ready().await;
        let claimed = ledger::claim_boot_obligations(gateway, self.name()).await;
        let boot_sends = if claimed.is_empty() {
            let (gw, bot) = (Arc::clone(gateway), Arc::clone(self));
            tokio::spawn(async move {
                ledger::arm_redelivery_timers(&gw, &bot).await;
            })
        } else {
            let (gw, bot) = (Arc::clone(gateway), Arc::clone(self));
            tokio::spawn(async move {
                let _ = ledger::redeliver_claimed_obligations(&gw, &bot, claimed).await;
            })
        };
        let yaml = live_settings().all(gateway.home.path());
        let now_moment = self.live.now();
        let drain_limit = resume::startup_restore_drain_timeout(&yaml, |name| {
            now_moment.variable(name).map(str::to_owned)
        });
        let (gw, bot) = (Arc::clone(gateway), Arc::clone(self));
        self.tasks.spawn(async move {
            let started = Instant::now();
            match drain_limit {
                Some(limit) => {
                    timeout(limit, boot_sends).await.ok();
                }
                None => {
                    boot_sends.await.ok();
                }
            }
            let resume_handles = resume::schedule_resume_pending_sessions(&gw, &bot).await;
            let resume_count = resume_handles.len();
            if resume_count > 0 {
                match drain_limit {
                    Some(limit) => {
                        let remaining = limit.saturating_sub(started.elapsed());
                        if timeout(remaining, join_all(resume_handles)).await.is_err() {
                            warn!(
                                target: RUN,
                                "Startup-restore gate released after {:.0}s with {resume_count} boot auto-resume \
                                 turn(s) still running; draining inbound queue now (resume slots already claimed, \
                                 so no duplicate agents). Slow turn(s) continue in the background.",
                                limit.as_secs_f64()
                            );
                        }
                    }
                    None => {
                        let _ = join_all(resume_handles).await;
                    }
                }
            }
            bot.startup_restore_in_progress.store(false, Release);
            bot.desk.finish_restore();
            let _ = queue::recover_native_sessions(&gw, &bot).await;
        });
    }

    /// Says at the end of the start that the bot connects later.
    pub(in crate::gateway) fn tell_of_retry(&self) {
        let name = self.name();
        if self.slot().queued.is_some() {
            info!(target: "gateway.run", "Starting reconnection watcher for 1 failed platform(s): {name}");
        }
    }

    /// Ends a failed first try. A later one follows if it can work.
    async fn first_try_failed(
        &self,
        gateway: &Gateway,
        adapter: Adapter,
        mut failure: Failure,
    ) -> Failure {
        let name = self.name();
        if failure.is_unexpected {
            error!(target: RUN, "✗ {name} error: {}", failure.text);
        } else {
            warn!(target: RUN, "✗ {name} failed to connect");
        }
        self.disconnect(&adapter, "defensive").await;
        failure.is_retryable &= !failure.is_foreign_conflict();
        self.write_state(gateway, &failure.change());
        if failure.is_retryable {
            self.queue(adapter, 1, FIRST_RETRY);
        }
        failure
    }

    async fn start_failed(&self, gateway: &Gateway, adapter: Adapter, failure: Failure) {
        let name = self.name();
        let failure = self.first_try_failed(gateway, adapter, failure).await;
        let reason = format!("{name}: {}", failure.text);
        if failure.is_retryable {
            warn!(
                target: RUN,
                "Gateway started with no connected platforms — 1 platform(s) queued for retry: {reason}"
            );
            warn!(
                target: RUN,
                "No adapter could be created for any of the 1 configured platform(s). Check that required \
                 dependencies are installed and credentials are set. Gateway will continue for cron job execution; \
                 platforms whose plugin may still register are queued for background retry."
            );
        } else if failure.is_foreign_conflict() {
            error!(target: RUN, "Gateway hit a non-retryable startup conflict: {reason}");
            gateway.end_for_the_bot(BotEnd {
                reason,
                state: "startup_failed",
                exit_code: WRONG_SETTINGS,
            });
        } else {
            gateway.ownership.park_a_platform();
            error!(
                target: RUN,
                "1 configured platform(s) failed to start and are parked (fix the reported error, then `hermes \
                 gateway restart`): {reason}. The gateway is DEGRADED — it serves local clients and cron with no \
                 messaging platform."
            );
        }
    }

    /// Makes a connection the one of the gateway. Returns whether it does not receive messages yet. `queued` is its
    /// number in the queue.
    fn publish(
        &self,
        gateway: &Gateway,
        adapter: &Adapter,
        queued: Option<u64>,
    ) -> Result<bool, Unpublished> {
        let mut slot = self.slot();
        if slot.has_stopped {
            return Err(Unpublished::Stopped);
        }
        if queued.is_some_and(|number| slot.queued(number).is_none()) {
            return Err(Unpublished::Superseded);
        }
        slot.adapter = Some(adapter.clone());
        slot.connected_since = Some(Instant::now());
        slot.queued = None;
        Ok(self.write_connected(gateway, adapter))
    }

    /// Returns whether the connection receives no messages yet.
    fn write_connected(&self, gateway: &Gateway, adapter: &Adapter) -> bool {
        let is_degraded = adapter.port.is_degraded();
        self.write_state(
            gateway,
            &PlatformChange {
                state: if is_degraded { "retrying" } else { "connected" },
                error: Some((None, is_degraded.then_some(DEGRADED))),
                needs_attention: Some(false),
                retrying: Some(Retrying::No),
            },
        );
        is_degraded
    }

    /// The connection `number` lost its messages, or gets them again.
    pub(super) fn receiving_changed(&self, gateway: &Gateway, number: u64) {
        let slot = self.slot();
        if let Some(adapter) = &slot.adapter
            && adapter.number == number
        {
            self.write_connected(gateway, adapter);
        }
    }

    fn queue(&self, predecessor: Adapter, attempts: u32, delay: Duration) {
        let now = Instant::now();
        let number = self.numbers.fetch_add(1, Relaxed);
        self.slot().queued.get_or_insert_with(|| Queued {
            number,
            attempts,
            next_retry: now + delay,
            since: now,
            is_flagged: false,
            predecessor,
        });
        self.has_queue.notify_one();
    }

    /// A connection failed after its start. Works in a task of its own, because the connection waits for nobody.
    pub(super) fn has_failed(
        self: &Arc<Self>,
        gateway: Arc<Gateway>,
        number: u64,
        error: &ConnectError,
    ) {
        let (bot, failure) = (Arc::clone(self), Failure::of(error));
        self.tasks
            .spawn(async move { bot.end_failed(&gateway, number, failure).await });
    }

    async fn end_failed(&self, gateway: &Gateway, number: u64, mut failure: Failure) {
        let name = self.name();
        let code = failure.code.unwrap_or("unknown");
        let taken = self
            .slot()
            .adapter
            .take_if(|adapter| adapter.number == number);
        let Some(adapter) = taken else {
            debug!(
                target: "gateway.run",
                "Ignoring stale fatal error from a superseded {name} adapter instance: {code}"
            );
            return;
        };
        error!(target: "gateway.run", "Fatal {name} adapter error ({code}): {}", failure.text);
        let is_contention = failure.is_retryable && code.ends_with("_polling_conflict");
        let pause = if is_contention {
            self.pause_of_contention()
        } else {
            Some(Duration::ZERO)
        };
        if pause.is_none() {
            let tries = CONTENTION_PAUSES.len();
            let text = |program: &str| {
                format!(
                    "{name} bot token is in use elsewhere: another process (another machine or a leftover gateway) \
                     kept polling it through {tries} reconnects. Stop that poller, then run '{program} gateway restart'."
                )
            };
            error!(target: "gateway.run", "{name}: {}", text("hermes"));
            failure = Failure {
                code: Some(HELD_ELSEWHERE),
                text: text("ferrmes"),
                is_retryable: false,
                ..failure
            };
        }
        self.write_state(
            gateway,
            &PlatformChange {
                needs_attention: pause.is_none().then_some(true),
                ..failure.change()
            },
        );
        if let Some(pause) = pause.filter(|_| failure.is_retryable) {
            self.queue(adapter.clone(), 0, pause);
            info!(target: "gateway.run", "{name} queued for background reconnection");
        }
        self.disconnect(&adapter, "fatal").await;
        if gateway.drain.is_cancelled() {
            return;
        }
        if failure.is_retryable {
            // The setting `on_all_adapters_down` decides only about a bot that is not in the queue, and such a bot
            // always is.
            if self.slot().adapter.is_none() {
                warn!(
                    target: "gateway.run",
                    "No connected messaging platforms remain, but 1 platform(s) queued for reconnection — gateway \
                     staying alive, watcher will retry in background."
                );
            }
        } else if failure.is_conflict() {
            error!(
                target: "gateway.run",
                "No connected messaging platforms remain. Shutting down gateway cleanly."
            );
            gateway.end_for_the_bot(BotEnd {
                reason: failure.text,
                state: "stopped",
                exit_code: 0,
            });
        } else {
            gateway.ownership.park_a_platform();
            gateway.turns_changed.notify_one();
            error!(
                target: RUN,
                "{name} is parked after a non-retryable error (fix it, then `hermes gateway restart`). The gateway \
                 is DEGRADED — it serves local clients and cron with no messaging platform. {}: {}",
                failure.code.unwrap_or("unknown"),
                failure.text
            );
        }
    }

    /// How long to wait while another program reads the messages of this bot. `None`: the gateway gives up.
    fn pause_of_contention(&self) -> Option<Duration> {
        let name = self.name();
        let mut slot = self.slot();
        let now = Instant::now();
        let count = match slot.contention {
            Some((count, last)) if now - last <= CONTENTION_EPISODE => count + 1,
            _ => 1,
        };
        slot.contention = Some((count, now));
        let Some(pause) = CONTENTION_PAUSES.get(count - 1) else {
            slot.contention = None;
            return None;
        };
        warn!(
            target: "gateway.run",
            "{name}: bot token still polled elsewhere; reconnect {count}/{} in {pause}s",
            CONTENTION_PAUSES.len()
        );
        Some(Duration::from_secs(*pause))
    }

    /// Tries a lost connection again until the gateway stops.
    async fn watch(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        let work = async {
            sleep(PAUSE).await;
            loop {
                let next = self.slot().queued.as_ref().map(|queued| queued.next_retry);
                match next {
                    None => self.has_queue.notified().await,
                    Some(next) => {
                        self.flag_a_long_failure(gateway);
                        if Instant::now() >= next {
                            self.reconnect(gateway).await;
                        }
                        sleep(PAUSE).await;
                    }
                }
            }
        };
        tokio::select! {
            () = gateway.drain.cancelled() => {}
            never = work => never,
        }
    }

    /// Says once that a bot fails for a long time. The tries go on.
    fn flag_a_long_failure(&self, gateway: &Gateway) {
        let name = self.name();
        let settings = live_settings().all(gateway.home.path()).to_json();
        let most = &settings["agent"]["reconnect_attention_after"];
        let most = most.as_f64().unwrap_or(7200.0);
        let mut slot = self.slot();
        let Some(queued) = slot.queued.as_mut() else {
            return;
        };
        let waited = queued.since.elapsed();
        if queued.is_flagged || queued.attempts < 1 || most <= 0.0 || waited.as_secs_f64() < most {
            return;
        }
        queued.is_flagged = true;
        warn!(
            target: "gateway.run",
            "{name} has been failing/reconnecting continuously for {:.1} hours ({} attempts) — flagging \
             NEEDS_ATTENTION. Retries continue, but this usually means a permanent problem (revoked credentials, \
             missing intents, broken sidecar). Check `hermes status` / `/platforms list`.",
            waited.as_secs_f64() / 3600.0,
            queued.attempts
        );
        self.write_state(
            gateway,
            &PlatformChange {
                state: "retrying",
                needs_attention: Some(true),
                retrying: Some(Retrying::Since(
                    Utc::now() - TimeDelta::from_std(waited).unwrap_or_default(),
                )),
                ..PlatformChange::default()
            },
        );
    }

    async fn reconnect(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        let name = self.name();
        let waiting = self.slot().queued.as_ref().map(|queued| {
            let predecessor = queued.predecessor.clone();
            (queued.number, queued.attempts + 1, predecessor)
        });
        let Some((number, attempt, predecessor)) = waiting else {
            return;
        };
        info!(target: "gateway.run", "Reconnecting {name} (attempt {attempt})...");
        let adapter = self.adapter(gateway);
        // A chat app does not send a confirmed message again, so the new connection must have it before it starts.
        adapter
            .channel
            .adopt_held_inbound(&*predecessor.channel.channel);
        let (_, usual) = self.live.app.times_to_connect();
        let limit = self.time_to_connect(usual);
        let failure = match self.connect(gateway, &adapter, limit, true).await {
            None => return,
            Some(Ok(())) => {
                let is_degraded = match self.publish(gateway, &adapter, Some(number)) {
                    Ok(is_degraded) => is_degraded,
                    Err(Unpublished::Stopped) => {
                        return self.disconnect(&adapter, "defensive").await;
                    }
                    Err(Unpublished::Superseded) => {
                        return self.discard(gateway, &adapter, None).await;
                    }
                };
                if is_degraded {
                    info!(
                        target: "gateway.run",
                        "⚠ {name} reconnected in degraded mode (receive path not yet confirmed)"
                    );
                } else {
                    info!(target: "gateway.run", "✓ {name} reconnected successfully");
                }
                let (gw, bot) = (Arc::clone(gateway), Arc::clone(self));
                self.tasks.spawn(async move {
                    let _ = ledger::redeliver_failed(&gw, &bot).await;
                    let _ = resume::schedule_resume_pending_sessions(&gw, &bot).await;
                    let _ = queue::recover_native_sessions(&gw, &bot).await;
                });
                return;
            }
            Some(Err(failure)) => failure,
        };
        if self.slot().queued(number).is_none() {
            return self.discard(gateway, &adapter, Some(&failure)).await;
        }
        self.write_state(gateway, &failure.change());
        if !failure.is_retryable {
            self.slot().queued = None;
            warn!(
                target: "gateway.run",
                "Reconnect {name}: non-retryable error ({}), removing from retry queue",
                failure.text
            );
            return self.disconnect(&adapter, "defensive").await;
        }
        let pause = LONGEST_RETRY.min(FIRST_RETRY * 2_u32.pow((attempt - 1).min(8)));
        let seconds = pause.as_secs();
        if !failure.is_unexpected {
            info!(target: "gateway.run", "Reconnect {name} failed, next retry in {seconds}s");
        }
        if let Some(queued) = self.slot().queued(number) {
            queued.attempts = attempt;
            queued.next_retry = Instant::now() + pause;
        }
        self.disconnect(&adapter, "defensive").await;
        if failure.is_unexpected {
            warn!(
                target: "gateway.run",
                "Reconnect {name} error: {}, next retry in {seconds}s", failure.text
            );
        }
        if let Some(queued) = self.slot().queued(number) {
            // It has the messages that nobody took yet.
            queued.predecessor = adapter;
        }
    }

    /// Ends a new try whose place in the queue is gone: the settings changed while it connected.
    async fn discard(&self, gateway: &Gateway, adapter: &Adapter, failure: Option<&Failure>) {
        let name = self.name();
        // Hermes sees an exception only after the connection ended, and says nothing then.
        if failure.is_none_or(|failure| !failure.is_unexpected) {
            info!(
                target: RUN,
                "Reconnect {name}: superseded or paused during connect, discarding"
            );
        }
        self.disconnect(adapter, "defensive").await;
        // An adapter that failed for a known reason keeps the state that it wrote (`_mark_disconnected`).
        if failure.is_none_or(|failure| failure.is_unexpected) {
            self.write_state(
                gateway,
                &PlatformChange {
                    state: "disconnected",
                    error: Some((None, None)),
                    ..PlatformChange::default()
                },
            );
        }
    }

    /// Ends the connection after the last turn. The answers on their way have the rest of the time for the turns.
    pub(in crate::gateway) async fn stop(&self, rest: Duration) {
        let began = Instant::now();
        self.redelivery_cancel.cancel();
        let limit = self.time_to_disconnect();
        within(limit.map(|limit| limit.max(rest)), self.desk.close()).await;
        self.lost_turn_notices.close();
        if timeout(queue::NOTICE_SHUTDOWN_GRACE, self.lost_turn_notices.wait())
            .await
            .is_err()
        {
            debug!(target: RUN, "Timed out waiting for lost-chat-turn notices during shutdown");
        }
        let adapter = {
            let mut slot = self.slot();
            slot.queued = None;
            slot.has_stopped = true;
            slot.adapter.take()
        };
        if let Some(adapter) = adapter {
            self.tear_down(&adapter, began, limit).await;
        }
        self.tasks.close();
        within(limit, self.tasks.wait()).await;
    }

    /// Ends a connection that the gateway had.
    async fn tear_down(&self, adapter: &Adapter, began: Instant, limit: Option<Duration>) {
        let name = self.name();
        if within(limit, adapter.channel.disconnect()).await {
            info!(target: RUN, "✓ {name} disconnected ({:.2}s)", began.elapsed().as_secs_f64());
        } else {
            warn!(
                target: RUN,
                "✗ {name} disconnect timed out after {:.1}s - forcing continue",
                limit.unwrap_or_default().as_secs_f64()
            );
        }
    }

    /// Writes the state of the connection for `gateway_state.json`.
    fn write_state(&self, gateway: &Gateway, change: &PlatformChange<'_>) {
        gateway.ownership.set_platform(self.name(), change);
        gateway.turns_changed.notify_one();
    }
}

/// A time in seconds that somebody wrote. `None`: no limit.
fn limit_of(name: &str, set: Option<String>, usual: Duration) -> Option<Duration> {
    let raw = set.unwrap_or_default().trim().to_owned();
    if raw.is_empty() {
        return Some(usual);
    }
    match raw.parse::<f64>() {
        Ok(seconds) if seconds.is_nan() || seconds <= 0.0 => None,
        Ok(seconds) => Some(Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)),
        Err(_) => {
            warn!(target: "gateway.run", "Ignoring invalid {name}='{raw}'");
            Some(usual)
        }
    }
}

async fn within(limit: Option<Duration>, work: impl Future<Output = ()>) -> bool {
    match limit {
        None => {
            work.await;
            true
        }
        Some(limit) => timeout(limit, work).await.is_ok(),
    }
}

/// The two ends that a connection needs from its gateway.
pub(super) fn both(gateway: &Weak<Gateway>, bot: &Weak<Bot>) -> Option<(Arc<Gateway>, Arc<Bot>)> {
    Some((gateway.upgrade()?, bot.upgrade()?))
}
