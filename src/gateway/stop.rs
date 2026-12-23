//! Why and how the gateway stops.
//!
//! A stop has two steps. First the gateway takes no more work, and its turns get some time to end.
//! Then it ends the turns that are left, and closes the connections. A restart comes only when no
//! work is left, and until then nothing changes for the clients.

use std::{
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Map, Value, json};
use tokio::signal::unix::{Signal, SignalKind, signal};

use super::{
    Gateway,
    config::Config,
    files::replace_file,
    health::{GatewayState, RuntimeStatus},
    marker::Marker,
    ownership::process_stat,
    unix_seconds,
};

/// How long the turns have to end after the gateway stopped them.
const TIME_TO_END_A_TURN: Duration = Duration::from_secs(5);
/// How long the connections have to send their last events when the gateway stops.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(5);
/// How long the agent has to stop its tools when the gateway stops.
const TIME_TO_END_THE_AGENT: Duration = Duration::from_secs(10);
/// A service manager starts a gateway again that ends with this code.
const RESTART_ME: u8 = 75;

/// The signals that ask the gateway to do something.
pub(super) struct Signals {
    terminate: Signal,
    interrupt: Signal,
    restart: Signal,
}

impl Signals {
    pub(super) fn listen() -> io::Result<Self> {
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
            restart: signal(SignalKind::user_defined1())?,
        })
    }
}

/// Why the gateway stops.
#[derive(Debug)]
pub(super) enum Ending {
    /// Ctrl-C, `hermes gateway stop`, or a new gateway that takes the place of this one.
    Planned,
    /// A SIGTERM that nobody announced, for example at the end of a container.
    Unplanned,
    /// Nobody used the gateway for this time.
    Idle(Duration),
    /// Somebody asked for a restart, and the service manager does it.
    Restart { is_forced: bool },
}

impl Ending {
    /// The `hermes` command starts a new gateway when it sees `idle_exit`.
    pub(super) fn drain_reason(&self) -> Option<&'static str> {
        match self {
            Self::Planned | Self::Unplanned | Self::Restart { .. } => None,
            Self::Idle(_) => Some("idle_exit"),
        }
    }

    /// The text for `gateway_state.json`, as in Hermes.
    fn exit_reason(&self) -> Option<String> {
        match self {
            Self::Planned | Self::Unplanned => None,
            Self::Idle(window) => Some(format!(
                "auto-started gateway idle for {:.0}s (gateway.unmanaged_idle_exit_seconds)",
                window.as_secs_f64()
            )),
            Self::Restart { .. } => Some("Gateway restart requested".to_owned()),
        }
    }

    /// The state that stays in the file. Hermes starts each gateway at the next start of a container
    /// that still has the state `running` there.
    fn last_state(&self) -> GatewayState {
        match self {
            Self::Unplanned => GatewayState::Running,
            Self::Planned | Self::Idle(_) | Self::Restart { .. } => GatewayState::Stopped,
        }
    }

    fn exit_code(&self) -> u8 {
        match self {
            Self::Planned | Self::Idle(_) => 0,
            // The service manager must start the gateway again.
            Self::Unplanned => 1,
            Self::Restart { .. } => RESTART_ME,
        }
    }
}

/// A restart that waits until the gateway has no work.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Restart {
    /// The running turns do not matter.
    is_forced: bool,
    /// An update joined a restart that waited already. When the update is called off, the restart stays.
    is_joined: bool,
    /// The name of the update that asked, if it has one. Only this update can call it off then.
    update: Option<String>,
}

/// What became of an update that is called off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CalledOff {
    /// The gateway goes on.
    Yes,
    /// A restart that waited before the update still waits.
    OnlyTheUpdate,
    /// Nothing waits, or the gateway already stops.
    No,
    /// Another update waits, or none. The gateway does not stop.
    NotThisOne,
}

impl Gateway {
    /// Returns when the gateway must stop. After that, it takes no more work.
    pub(super) async fn reason_to_stop(
        &self,
        mut signals: Signals,
        config: &Config,
        can_be_idle: bool,
    ) -> Ending {
        let ending = tokio::select! {
            _ = signals.terminate.recv() => {
                let is_planned = self.markers.take(Marker::Takeover) || self.markers.take(Marker::PlannedStop);
                if is_planned { Ending::Planned } else { Ending::Unplanned }
            }
            _ = signals.interrupt.recv() => Ending::Planned,
            () = self.planned_stop() => Ending::Planned,
            never = self.obey_restart_signals(signals.restart) => never,
            never = self.obey_the_operator() => never,
            is_forced = self.restart(config.restart_warning()) => Ending::Restart { is_forced },
            window = self.idle(can_be_idle) => Ending::Idle(window),
        };
        self.close(&self.hold_door());
        ending
    }

    /// Returns when a file in the home asks this gateway to stop. Not each stop comes with a signal.
    async fn planned_stop(&self) {
        const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(500);
        loop {
            tokio::time::sleep(TIME_BETWEEN_LOOKS).await;
            if self.markers.is_for_me(Marker::PlannedStop) && self.markers.take(Marker::PlannedStop)
            {
                return;
            }
        }
    }

    async fn obey_restart_signals(&self, mut signal: Signal) -> ! {
        while signal.recv().await.is_some() {
            tracing::info!("a signal asks for a restart");
            self.restart.send_if_modified(|restart| {
                let is_new = restart.is_none();
                restart.get_or_insert_default();
                is_new
            });
        }
        std::future::pending().await
    }

    /// Shows the state `draining` while a file in the home asks for it.
    ///
    /// The operator of a hosted gateway writes this file, and waits until the gateway has no work.
    async fn obey_the_operator(&self) -> ! {
        const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
        let computer = computer_run();
        loop {
            let is_asked = self.is_asked_to_run_dry(&computer).await;
            if self
                .host_of_chats
                .runs_dry
                .swap(is_asked, Ordering::Relaxed)
                != is_asked
            {
                tracing::info!(
                    is_asked,
                    "the operator changed whether the gateway runs dry"
                );
                self.health
                    .update(|status| status.gateway_state = self.working_state());
            }
            tokio::time::sleep(TIME_BETWEEN_LOOKS).await;
        }
    }

    async fn is_asked_to_run_dry(&self, computer: &str) -> bool {
        const LONGEST_RUN: TimeDelta = TimeDelta::hours(1);
        let Ok(text) = tokio::fs::read(self.home.path().join(".drain_request.json")).await else {
            return false;
        };
        // A file that cannot be understood counts, as in Hermes.
        let request: Map<String, Value> = serde_json::from_slice(&text).unwrap_or_default();
        let field = |name| request.get(name).and_then(Value::as_str);
        // The file can survive the computer that it was for.
        let is_for_another = field("epoch")
            .is_some_and(|epoch| !epoch.is_empty() && !computer.is_empty() && epoch != computer);
        let is_old = field("requested_at")
            .and_then(|time| time.parse::<DateTime<Utc>>().ok())
            .is_some_and(|time| Utc::now() - time > LONGEST_RUN);
        !is_for_another && !is_old
    }

    /// The state of a gateway that does not stop.
    fn working_state(&self) -> GatewayState {
        if self.host_of_chats.runs_dry.load(Ordering::Relaxed) {
            GatewayState::Draining
        } else {
            GatewayState::Running
        }
    }

    pub(super) fn waits_for_a_restart(&self) -> bool {
        self.restart.borrow().is_some()
    }

    /// Asks for a restart because of an update. Returns whether a restart waited already, or `None`
    /// if the gateway stops anyway.
    pub(super) fn restart_for_update(
        &self,
        is_forced: bool,
        update: Option<String>,
    ) -> Option<bool> {
        let _door = self.hold_door();
        if self.is_closing() {
            return None;
        }
        let mut is_joined = false;
        self.restart.send_modify(|restart| {
            is_joined = restart.is_some();
            let restart = restart.get_or_insert_default();
            restart.is_forced |= is_forced;
            restart.is_joined |= is_joined && !is_forced;
            restart.update = update;
        });
        Some(is_joined)
    }

    /// Calls off the restart for an update. `update` is its name, if the update gave one.
    pub(super) fn call_off_update(&self, update: Option<&Value>) -> CalledOff {
        let _door = self.hold_door();
        let mut result = CalledOff::No;
        self.restart.send_if_modified(|restart| {
            let waiting = restart
                .as_ref()
                .and_then(|restart| restart.update.as_deref());
            if update.is_some_and(|name| name.as_str().is_none() || name.as_str() != waiting) {
                if !self.is_closing() {
                    result = CalledOff::NotThisOne;
                }
                return false;
            }
            if self.is_closing() {
                return false;
            }
            result = match restart {
                None => CalledOff::No,
                Some(waiting) if waiting.is_joined => {
                    waiting.is_joined = false;
                    waiting.update = None;
                    CalledOff::OnlyTheUpdate
                }
                Some(_) => {
                    *restart = None;
                    CalledOff::Yes
                }
            };
            result != CalledOff::No
        });
        result
    }

    /// Returns when somebody asked for a restart and no work is left, or when the work does not matter.
    async fn restart(&self, warning: Option<Duration>) -> bool {
        const TIME_BETWEEN_CHECKS: Duration = Duration::from_millis(100);
        const TIME_BETWEEN_STATUSES: Duration = Duration::from_secs(30);
        let mut plans = self.restart.subscribe();
        loop {
            if plans.wait_for(Option::is_some).await.is_err() {
                return std::future::pending().await;
            }
            let started = Instant::now();
            let mut last_status = None::<Instant>;
            let mut last_warning = started;
            loop {
                let Some(plan) = plans.borrow_and_update().clone() else {
                    break;
                };
                if self.close_if(|| plan.is_forced || self.turns.is_empty()) {
                    return plan.is_forced;
                }
                if last_status.is_none_or(|last| last.elapsed() >= TIME_BETWEEN_STATUSES) {
                    last_status = Some(Instant::now());
                    self.show_work(|status| status.restart_requested = true);
                }
                if warning
                    .is_some_and(|time| last_warning.elapsed() >= time.max(TIME_BETWEEN_STATUSES))
                {
                    last_warning = Instant::now();
                    let waited = started.elapsed().as_secs();
                    tracing::warn!(waited, work = ?self.work(), "the restart still waits for work");
                }
                // A new plan counts at once.
                let next = tokio::time::timeout(TIME_BETWEEN_CHECKS, plans.changed());
                if matches!(next.await, Ok(Err(_))) {
                    return std::future::pending().await;
                }
            }
            self.health.update(|status| {
                status.gateway_state = self.working_state();
                status.restart_requested = false;
                status.active_work = None;
            });
        }
    }

    /// Returns when nobody used the gateway for the time in the settings. The settings can change.
    async fn idle(&self, can_be_idle: bool) -> Duration {
        const LONGEST_INTERVAL: Duration = Duration::from_secs(30);
        const SHORTEST_INTERVAL: Duration = Duration::from_millis(500);
        let window = if can_be_idle {
            self.idle_window().await
        } else {
            None
        };
        let Some(window) = window else {
            return std::future::pending().await;
        };
        let interval = (window / 4).clamp(SHORTEST_INTERVAL, LONGEST_INTERVAL);
        let mut idle_since = None;
        loop {
            tokio::time::sleep(interval).await;
            let window = self.idle_window().await;
            let Some(window) = window.filter(|window| !self.is_used(*window)) else {
                idle_since = None;
                continue;
            };
            // Two looks, so that no work is missed that comes and goes between them.
            let since = *idle_since.get_or_insert_with(Instant::now);
            if window > interval && since.elapsed() < interval {
                continue;
            }
            if self.close_if(|| !self.is_used(window)) {
                return window;
            }
        }
    }

    /// The time from the settings. A file that cannot be read is the same as an empty one, as in Hermes.
    async fn idle_window(&self) -> Option<Duration> {
        match Config::read(self.home.path()).await {
            Ok(config) => config.idle_exit(),
            Err(error) => {
                tracing::debug!(%error, "cannot read the settings for the time without work");
                Config::default().idle_exit()
            }
        }
    }

    /// Writes in the status that the gateway waits for its work, and changes it more.
    fn show_work(&self, change: impl FnOnce(&mut RuntimeStatus)) {
        let work = self.work();
        self.health.update(|status| {
            status.gateway_state = GatewayState::Draining;
            status.active_work = Some(work).filter(|work| !work.is_empty());
            change(status);
        });
    }

    /// Waits for the turns or ends them, lets the clients see how they ended, and closes the connections.
    pub(super) async fn stop(&self, ending: Ending, drain_time: Option<Duration>) -> ExitCode {
        let drain_time = match ending {
            Ending::Restart { is_forced: true } => Some(Duration::ZERO),
            _ => drain_time,
        };
        let ending = self.ending.get_or_init(|| ending);
        let is_restart = matches!(ending, Ending::Restart { .. });
        self.show_work(|status| status.restart_requested = is_restart);
        self.turns.close();
        let has_ended = if let Some(time) = drain_time {
            tokio::time::timeout(time, self.turns.wait()).await.is_ok()
        } else {
            self.turns.wait().await;
            true
        };
        if !has_ended {
            self.agent().stop(is_restart);
            if tokio::time::timeout(TIME_TO_END_A_TURN, self.turns.wait())
                .await
                .is_err()
            {
                tracing::warn!("a turn did not end in time");
            }
        }
        self.hang_up.cancel();
        if tokio::time::timeout(TIME_TO_END_THE_AGENT, self.agent().close())
            .await
            .is_err()
        {
            tracing::warn!("the agent did not end in time");
        }
        self.connections.close();
        if tokio::time::timeout(TIME_TO_SAY_GOODBYE, self.connections.wait())
            .await
            .is_err()
        {
            tracing::warn!("a client did not close its connection in time");
        }
        if has_ended {
            note_clean_end(self.home.path());
        }
        if is_restart {
            note_restart(self.home.path());
        }
        self.health
            .finish(|status| {
                status.gateway_state = ending.last_state();
                status.exit_reason = ending.exit_reason();
                status.active_work = None;
            })
            .await;
        let code = ending.exit_code();
        self.life.end(code);
        code.into()
    }
}

/// The name that Hermes gives to one run of this computer or container.
fn computer_run() -> String {
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let first_process = process_stat("1").map(|(_, start_time)| start_time.to_string());
    match (boot.trim(), first_process) {
        ("", None) => String::new(),
        (boot, first_process) => format!("{boot}:{}", first_process.unwrap_or_default()),
    }
}

/// The file that says to the next gateway that no turn was cut.
fn clean_end(home: &Path) -> PathBuf {
    home.join(".clean_shutdown")
}

pub(super) fn forget_clean_end(home: &Path) {
    match std::fs::remove_file(clean_end(home)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(%error, "cannot remove the note about the last end");
        }
        _ => {}
    }
}

fn note_clean_end(home: &Path) {
    if let Err(error) = std::fs::write(clean_end(home), "") {
        tracing::debug!(%error, "cannot write the note about this end");
    }
}

/// Lets the next gateway tell the chat apps that it is back.
fn note_restart(home: &Path) {
    let record = json!({"requested_at": unix_seconds(), "via_service": true, "detached": false});
    let written = replace_file(&home.join(".restart_pending.json"), |file| {
        Ok(serde_json::to_writer(file, &record)?)
    });
    if let Err(error) = written {
        tracing::debug!(%error, "cannot write the note about the restart");
    }
}
