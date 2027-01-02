//! The chat apps of one gateway together: what Hermes does and says for all its platforms at once.
//!
//! The steps, the log lines and the texts are from `gateway/run_startup.py` and `gateway/run_adapters.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    io,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use ferrmes_channels::{Platform, RelaySettings, python_text};
use futures_util::future::join_all;
use serde_json::Value;
use tokio::{
    sync::Notify,
    time::{Instant, sleep, timeout},
};
use tokio_util::task::task_tracker::TaskTrackerToken;
use tracing::{error, info, warn};

use super::{
    a2a::AgentToAgent,
    api_server::ApiServer,
    app::App,
    commands::BusyMode,
    config::{HomeChannel, StartGate, Warned},
    connection::Connection,
    display::is_true,
    email::Email,
    ledger,
    live::{LiveProfile, Profiles},
    platform_changes::Changes,
    queue,
    relay::{self, Relay},
    resume,
    runner::{Bot, Failure, WRONG_SETTINGS},
    sms::Sms,
    strip,
    telegram::Telegram,
    webhook::Webhook,
    whatsapp::WhatsApp,
    whatsapp_business::WhatsAppBusiness,
};
use crate::gateway::{BotEnd, Gateway, Manner, plugins::live_settings};

const RUN: &str = "gateway.run";
/// The first look at the bots that wait for their next try, and the time between two looks.
const PAUSE: Duration = Duration::from_secs(10);

/// The chat apps that the agent can talk through. They start, stop and stand in an answer in this order.
pub(super) const APPS: [&dyn App; 9] = [
    &Telegram,
    &WhatsApp,
    &WhatsAppBusiness,
    &Email,
    &Sms,
    &ApiServer,
    &Webhook,
    &Relay,
    &AgentToAgent,
];

/// The platforms whose lists of allowed people count for [`Bots::check_who_may_write`] (`_ALLOWLIST_ENV_PLATFORMS`).
const WITH_LISTS: [&str; 12] = [
    "TELEGRAM",
    "DISCORD",
    "WHATSAPP",
    "WHATSAPP_CLOUD",
    "SLACK",
    "SIGNAL",
    "EMAIL",
    "SMS",
    "MATTERMOST",
    "MATRIX",
    "BLUEBUBBLES",
    "A2A",
];
const OTHER_LISTS: [&str; 4] = [
    "SIGNAL_GROUP_ALLOWED_USERS",
    "TELEGRAM_GROUP_ALLOWED_USERS",
    "TELEGRAM_GROUP_ALLOWED_CHATS",
    "GATEWAY_ALLOWED_USERS",
];

/// One bot for each chat app, also for an app that is off.
pub(in crate::gateway) struct Bots {
    all: Vec<Arc<Bot>>,
    /// The chat app whose settings cannot be read. No bot is there then, as Hermes reads all of them together.
    mistake: Option<&'static str>,
    pub(super) changes: Changes,
    /// The settings of each chat app, also of one whose messages only come through the relay.
    pub(super) profiles: Arc<Profiles>,
    /// Whether this gateway ends another one that uses the same bot.
    can_take_over: bool,
    /// A bot waits for its next try.
    pub(super) has_queue: Notify,
}

impl Bots {
    /// Links the account of a person with the shared bot of a connector, or shows the links (`relay_link_verb`). The
    /// secret for the connector is only in this process.
    pub(in crate::gateway) async fn link(&self, home: &Path, params: &Value) -> Value {
        let settings = self.profiles.relay(home).map_or_else(
            || RelaySettings::read(home.to_owned(), &Value::Null, |_| None),
            |live| relay::settings(&live),
        );
        settings.link_verb(params).await
    }

    /// Reads the settings of each chat app.
    pub(in crate::gateway) fn open(home: &Path, manner: Manner) -> Self {
        Self::of(&APPS, home, manner)
    }

    fn of(apps: &[&'static dyn App], home: &Path, manner: Manner) -> Self {
        let changes = Changes::since(home);
        let resume_claims = Arc::new(Mutex::default());
        let profiles = Arc::new(Profiles::default());
        let (mut all, mut mistake) = (Vec::new(), None);
        for app in apps {
            let warned = if all.is_empty() {
                Warned::default()
            } else {
                Warned::of_the_next_app()
            };
            let claims = Arc::clone(&resume_claims);
            let Some(bot) = Bot::new(*app, home, warned, &profiles, claims) else {
                all.clear();
                mistake = Some(app.log_name());
                break;
            };
            all.push(bot);
        }
        Self {
            all,
            mistake,
            changes,
            profiles,
            can_take_over: manner.replaces,
            has_queue: Notify::new(),
        }
    }

    /// No bots, because nobody can read the settings of one.
    #[cfg(test)]
    pub(in crate::gateway) fn with_a_mistake(home: &Path) -> Self {
        let manner = Manner {
            is_only_for_chats: false,
            replaces: false,
            is_forced: false,
        };
        Self {
            mistake: Some(Telegram.log_name()),
            ..Self::of(&[], home, manner)
        }
    }

    pub(super) fn all(&self) -> &[Arc<Bot>] {
        &self.all
    }

    /// The chat app whose settings had a mistake when the gateway started.
    pub(in crate::gateway) const fn mistake(&self) -> Option<&'static str> {
        self.mistake
    }

    /// Counts one piece of work for all bots until the tokens are dropped. [`Self::stop`] waits for it.
    pub(super) fn tokens(&self) -> Vec<TaskTrackerToken> {
        self.all.iter().map(|bot| bot.token()).collect()
    }

    /// Whether a chat app is connected now.
    pub(super) fn has_connection(&self) -> bool {
        self.all.iter().any(|bot| bot.channel().is_some())
    }

    /// The names of the chat apps that wait for their next try.
    pub(super) fn waiting(&self) -> Vec<&'static str> {
        let waiting = self.all.iter().filter(|bot| bot.waits_for_its_next_try());
        waiting.map(|bot| bot.name()).collect()
    }

    /// The connected chat apps, and since when they are.
    pub(in crate::gateway) fn connected(&self) -> Vec<(std::time::Instant, &'static str)> {
        let since = |bot: &Arc<Bot>| Some((bot.connected_since()?, bot.name()));
        self.all.iter().filter_map(since).collect()
    }

    /// Whether the gateway must not end without work: a message can come at any time. Nobody knows if a bot with
    /// settings that cannot be read should run, so it holds the gateway, as each unreadable source does in `busy_reason`
    /// of Hermes.
    pub(in crate::gateway) fn holds_the_gateway(&self, is_only_for_chats: bool) -> bool {
        let could_run = !is_only_for_chats;
        (could_run && self.mistake.is_some())
            || self
                .all
                .iter()
                .any(|bot| bot.is_live() || (could_run && bot.live.profile().enabled))
    }

    /// The connection of a chat app, if it has one now.
    pub(super) fn connection(&self, platform: Platform) -> Option<Arc<Connection>> {
        let mut bots = self.all.iter();
        bots.find(|bot| bot.live.app.platform() == platform)?
            .channel()
    }

    /// The chat apps that the model reads about, by their names, and the home channels of these
    /// (`get_connected_platforms` in `gateway/config.py`).
    pub(super) fn places(&self) -> (Vec<Platform>, Vec<(Platform, HomeChannel)>) {
        let apps = self
            .all
            .iter()
            .map(|bot| (bot.live.app, bot.live.profile()));
        let mut apps: Vec<_> = apps
            .filter(|(app, profile)| profile.is_connected(*app))
            .collect();
        apps.sort_by_key(|(app, _)| app.name());
        let homes = apps
            .iter()
            .filter_map(|(app, profile)| Some((app.platform(), profile.home_channel.clone()?)));
        let homes = homes.collect();
        (apps.iter().map(|(app, _)| app.platform()).collect(), homes)
    }

    /// Routes of conversations that currently have an active turn.
    pub(in crate::gateway) fn active_routes(&self) -> Vec<String> {
        self.all
            .iter()
            .flat_map(|bot| bot.active_routes())
            .collect()
    }

    /// True if any conversation currently has a turn opening, working, or delivering.
    pub(in crate::gateway) fn has_in_flight_turns(&self) -> bool {
        self.all.iter().any(|bot| bot.has_in_flight_turns())
    }

    /// The chat apps whose messages come only through the relay.
    pub(super) fn without_a_bot(&self) -> Vec<Arc<LiveProfile>> {
        let mut others = self.profiles.all();
        others.retain(|live| !self.all.iter().any(|bot| Arc::ptr_eq(&bot.live, live)));
        others
    }

    /// A turn of one chat app reads `.env` again for all of them, because Hermes has one environment.
    pub(super) fn read_variables(&self) -> io::Result<()> {
        let all = self.profiles.all();
        all.iter().try_for_each(|live| live.read_variables())
    }

    /// `/busy` counts in each chat app. Before it saves its mode, see `LiveProfile::prepare_for_busy`.
    pub(super) fn prepare_for_busy(&self) -> io::Result<()> {
        let all = self.profiles.all();
        all.iter().try_for_each(|live| live.prepare_for_busy())
    }

    pub(super) fn set_busy_mode(&self, mode: BusyMode) {
        for live in self.profiles.all() {
            live.set_busy_mode(mode);
        }
    }

    /// Connects each bot whose settings ask for it. Returns the chat apps that are connected, or `None` when the gateway
    /// ends.
    pub(in crate::gateway) async fn start(
        &self,
        gateway: &Arc<Gateway>,
    ) -> Option<Vec<&'static str>> {
        // The stop waits for the start, so a connection that comes late does not outlive the gateway.
        let _start = self.tokens();
        if self.mistake.is_some() {
            return Some(Vec::new());
        }
        if gateway.drain.is_cancelled() {
            return None;
        }
        let wanted = self.all.iter().filter(|bot| {
            let gate = bot
                .live
                .profile()
                .start_gate(bot.live.app, gateway.is_only_for_chats);
            gate != StartGate::Off
        });
        let wanted: Vec<_> = wanted.cloned().collect();
        self.changes.note_start(&wanted).await;
        if let Err(reason) = self.check_who_may_write() {
            error!(target: RUN, "Gateway exiting cleanly: {reason}");
            gateway.end_for_the_bot(BotEnd {
                reason,
                state: "startup_failed",
                exit_code: 0,
            });
            return None;
        }
        relay::register(gateway, &self.all).await;
        let mut wrong = wanted.iter();
        if let Some(reason) = wrong.find_map(|bot| bot.live.app.wrong_setting(&bot.live)) {
            eprintln!("ValueError: {reason}");
            gateway.end_for_the_bot(BotEnd {
                reason,
                state: "starting",
                exit_code: 1,
            });
            return None;
        }
        for bot in &wanted {
            bot.hold_messages();
        }
        let Some((connected, failed)) = self.connect(gateway, &wanted, self.can_take_over).await
        else {
            for bot in &wanted {
                bot.let_messages_go();
            }
            return None;
        };
        let is_connected = |bot: &Arc<Bot>| connected.iter().any(|other| Arc::ptr_eq(bot, other));
        let others: Vec<_> = wanted.iter().filter(|bot| !is_connected(bot)).collect();
        for bot in &others {
            bot.let_messages_go();
        }
        if connected.is_empty() {
            for bot in others {
                let (gateway, bot) = (Arc::clone(gateway), Arc::clone(bot));
                Arc::clone(&bot).spawn(async move {
                    ledger::cleanup_boot_obligations_disconnected(&gateway, &bot).await;
                });
            }
        } else {
            restore(gateway, &connected).await;
        }
        tell_of_failures(gateway, wanted.len(), connected.len(), &failed);
        if gateway.bot_end.initialized() || gateway.drain.is_cancelled() {
            return None;
        }
        if !gateway.is_only_for_chats {
            let gateway = Arc::clone(gateway);
            tokio::spawn(async move { gateway.bots.watch(&gateway).await });
        }
        Some(connected.iter().map(|bot| bot.name()).collect())
    }

    /// Warns if no variable says who may write to the bots. The error is the reason for an end: a bot lets everybody in, and
    /// no variable allows that (`_start_check_access_policy`). Hermes has one environment, and here each bot has what its
    /// settings put there.
    fn check_who_may_write(&self) -> Result<(), String> {
        let enabled = || {
            let bots = self.all.iter().map(|bot| &*bot.live);
            bots.filter(|live| live.profile().enabled)
        };
        let has = |name: &str, is_set: fn(&str) -> bool| {
            let mut values = self.all.iter().filter_map(|bot| bot.live.variable(name));
            values.any(|value| is_set(&value))
        };
        let is_filled = |value: &str| !value.is_empty();
        let is_yes = |value: &str| ["true", "1", "yes"].contains(&value.to_lowercase().as_str());
        let has_list = OTHER_LISTS.iter().any(|name| has(name, is_filled));
        let is_open = has("GATEWAY_ALLOW_ALL_USERS", is_yes);
        let of_an_app = |app: &&str| {
            has(&format!("{app}_ALLOWED_USERS"), is_filled)
                || has(&format!("{app}_ALLOW_ALL_USERS"), is_yes)
        };
        let has_people = enabled().any(|live| live.app.is_for_people());
        if has_people && !has_list && !is_open && !WITH_LISTS.iter().any(of_an_app) {
            warn!(
                target: RUN,
                "No env user allowlists configured. Messaging platforms default to pairing/allowlist policies and will \
                 deny unknown senders unless you configure platform allowlists (e.g., TELEGRAM_ALLOWED_USERS=your_id) \
                 or explicitly opt in with GATEWAY_ALLOW_ALL_USERS=true plus dm_policy/group_policy: open on the \
                 platform."
            );
        }
        for live in enabled().filter(|live| live.app.has_own_policies()) {
            let profile = live.profile();
            let policy = |setting: &str, variable: &str| {
                let set = profile.extra.get(setting).filter(|policy| is_true(policy));
                let policy = set
                    .map(python_text)
                    .or_else(|| live.variable(&live.app.variable(variable)));
                strip(&policy.unwrap_or_default()).to_lowercase() == "open"
            };
            let of_app = live.app.variable("ALLOW_ALL_USERS");
            if (policy("dm_policy", "DM_POLICY") || policy("group_policy", "GROUP_POLICY"))
                && !is_open
                && !has(&of_app, is_yes)
            {
                let app = live.app.name();
                error!(
                    target: RUN,
                    "Refusing to start: {app} has dm_policy/group_policy set to 'open' but neither \
                     GATEWAY_ALLOW_ALL_USERS nor {of_app} is enabled."
                );
                return Err(format!("{app}: open policy without allow-all opt-in"));
            }
        }
        Ok(())
    }

    /// Connects these bots at the same time. What came of each one counts when all of them are ready, in their order
    /// (`_start_connect_pending` and `_start_aggregate_connect_results`). A bot that cannot start is neither connected nor
    /// failed. `None`: the gateway ends.
    pub(super) async fn connect(
        &self,
        gateway: &Arc<Gateway>,
        bots: &[Arc<Bot>],
        takes_over: bool,
    ) -> Option<(Vec<Arc<Bot>>, Vec<(Arc<Bot>, Failure)>)> {
        let ready = bots
            .iter()
            .filter_map(|bot| Some((bot, bot.prepare(gateway)?)));
        let (bots, adapters): (Vec<_>, Vec<_>) = ready.unzip();
        // Nothing in Hermes takes an error of the constructor of its API server, so the start of the gateway breaks off.
        if let Err(problem) = gateway.api.begin().await
            && !gateway.runtime_ready.initialized()
        {
            eprintln!("{problem}");
            gateway.end_for_the_bot(BotEnd {
                reason: problem,
                state: "startup_failed",
                exit_code: 1,
            });
            return None;
        }
        let tries = bots.iter().zip(adapters);
        let tries = tries.map(|(bot, adapter)| bot.try_first(gateway, adapter, takes_over));
        let tries = join_all(tries).await;
        let is_over = tries.iter().any(Option::is_none);
        let (mut connected, mut failed) = (Vec::new(), Vec::new());
        let mut is_stopped = is_over;
        for (bot, tried) in bots.iter().zip(tries) {
            let Some((adapter, done)) = tried else {
                continue;
            };
            match done {
                Ok(()) if is_over => bot.disconnect(&adapter, "defensive").await,
                Ok(()) => {
                    if bot.publish_first(gateway, &adapter).await {
                        connected.push(Arc::clone(bot));
                    } else {
                        is_stopped = true;
                    }
                }
                Err(_) if is_over => {}
                Err(failure) => {
                    let failure = bot.first_try_failed(gateway, adapter, failure).await;
                    failed.push((Arc::clone(bot), failure));
                }
            }
        }
        (!is_stopped).then_some((connected, failed))
    }

    /// Tries each lost connection again until the gateway stops (`_platform_reconnect_watcher`).
    async fn watch(&self, gateway: &Arc<Gateway>) {
        let _work = self.tokens();
        let work = async {
            sleep(PAUSE).await;
            loop {
                if self.waiting().is_empty() {
                    self.has_queue.notified().await;
                    continue;
                }
                for bot in &self.all {
                    bot.try_again(gateway).await;
                }
                sleep(PAUSE).await;
            }
        };
        tokio::select! {
            () = gateway.drain.cancelled() => {}
            never = work => never,
        }
    }

    /// Says at the end of the start which bots connect later.
    pub(in crate::gateway) fn tell_of_retry(&self) {
        let waiting = self.waiting();
        if !waiting.is_empty() {
            info!(
                target: RUN,
                "Starting reconnection watcher for {} failed platform(s): {}",
                waiting.len(),
                waiting.join(", ")
            );
        }
    }

    /// Ends each bot after its last turn: first the connected `platforms` in this order, then the others. `rest` is what
    /// is left of the time for the turns, and `end_other` ends a platform that is no bot.
    pub(in crate::gateway) async fn stop(
        &self,
        gateway: &Arc<Gateway>,
        platforms: &[&str],
        rest: impl Fn() -> Duration,
        end_other: impl Fn(),
    ) {
        let named = |name: &&str| self.all.iter().find(|bot| bot.name() == *name);
        let others = self.all.iter();
        let others = others.filter(|bot| !platforms.contains(&bot.name()));
        // An answer can go out through the connection of another app, so no connection ends before the last turn.
        join_all(self.all.iter().map(|bot| bot.end_turns(rest()))).await;
        for bot in platforms.iter().map(named).chain(others.map(Some)) {
            let Some(bot) = bot else {
                end_other();
                continue;
            };
            bot.stop().await;
            bot.save_waiting_commands(gateway).await;
        }
    }
}

/// Says what the failed starts mean for the gateway, and ends it if another one has the bots
/// (`_start_handle_no_connections`). `wanted` is the number of all bots that the settings ask for.
fn tell_of_failures(
    gateway: &Gateway,
    wanted: usize,
    connected: usize,
    failed: &[(Arc<Bot>, Failure)],
) {
    let of = |is_retryable| {
        let failed = failed.iter();
        let failed = failed.filter(move |(_, failure)| failure.is_retryable == is_retryable);
        let reasons = failed.map(|(bot, failure)| format!("{}: {}", bot.name(), failure.text));
        let reasons: Vec<_> = reasons.collect();
        (reasons.len(), reasons.join("; "))
    };
    let ((retries, to_retry), (parks, to_park)) = (of(true), of(false));
    if connected > 0 {
        if parks > 0 {
            gateway.ownership.park_a_platform();
            error!(
                target: RUN,
                "{parks} configured platform(s) failed to start and are parked (fix the reported error, then `hermes \
                 gateway restart`): {to_park}. The gateway is DEGRADED — it serves the remaining platform(s) with \
                 those unserved."
            );
        }
        return;
    }
    if parks > 0 && retries == 0 {
        if failed
            .iter()
            .any(|(_, failure)| failure.is_foreign_conflict())
        {
            error!(target: RUN, "Gateway hit a non-retryable startup conflict: {to_park}");
            error!(target: RUN, "Gateway exiting cleanly: {to_park}");
            gateway.end_for_the_bot(BotEnd {
                reason: to_park,
                state: "startup_failed",
                exit_code: WRONG_SETTINGS,
            });
            return;
        }
        gateway.ownership.park_a_platform();
        error!(
            target: RUN,
            "{parks} configured platform(s) failed to start and are parked (fix the reported error, then `hermes \
             gateway restart`): {to_park}. The gateway is DEGRADED — it serves local clients and cron with no \
             messaging platform."
        );
        return;
    }
    if parks > 0 {
        gateway.ownership.park_a_platform();
        error!(
            target: RUN,
            "{parks} platform(s) fatally misconfigured and parked: {to_park}. Staying alive so retryable platforms \
             can recover."
        );
    }
    if wanted == 0 {
        warn!(target: RUN, "No messaging platforms enabled.");
        info!(target: RUN, "Gateway will continue running for cron job execution.");
        return;
    }
    if retries > 0 {
        warn!(
            target: RUN,
            "Gateway started with no connected platforms — {retries} platform(s) queued for retry: {to_retry}"
        );
    }
    warn!(
        target: RUN,
        "No adapter could be created for any of the {wanted} configured platform(s). Check that required dependencies \
         are installed and credentials are set. Gateway will continue for cron job execution; platforms whose plugin \
         may still register are queued for background retry."
    );
}

/// Runs the ordered boot restore sequence (matching Hermes `run_startup.py`) while live inbound messages stay queued in
/// each `Desk`:
/// 1. Wait for `topics::prepare` and `chats::restore`.
/// 2. Inline claim of boot delivery obligations (clears `resume_pending` on those sessions).
/// 3. Spawn boot obligation redelivery and schedule fresh authorized `resume_pending` turns.
/// 4. Bounded wait (default 30s), then open the inbound gate, drain queued inbound, and run canonical
///    `session_admissions` recovery.
async fn restore(gateway: &Arc<Gateway>, bots: &[Arc<Bot>]) {
    let (own, bots): (Vec<_>, Vec<_>) = bots
        .iter()
        .cloned()
        .partition(|bot| bot.live.app.has_own_queue());
    for bot in own {
        bot.let_messages_go();
    }
    let mut claimed = Vec::new();
    for bot in &bots {
        bot.desk.wait_ready().await;
        claimed.push(ledger::claim_boot_obligations(gateway, bot).await);
    }
    let boot_sends = {
        let (gateway, bots) = (Arc::clone(gateway), bots.clone());
        tokio::spawn(async move {
            for (bot, claimed) in bots.iter().zip(claimed) {
                if claimed.is_empty() {
                    ledger::arm_redelivery_timers(&gateway, bot).await;
                } else {
                    let _ = ledger::redeliver_claimed_obligations(&gateway, bot, claimed).await;
                }
            }
        })
    };
    let Some(first) = bots.first() else {
        return;
    };
    let yaml = live_settings().all(gateway.home.path());
    let now_moment = first.live.now();
    let drain_limit = resume::startup_restore_drain_timeout(&yaml, |name| {
        now_moment.variable(name).map(str::to_owned)
    });
    let (gateway, first) = (Arc::clone(gateway), Arc::clone(first));
    first.spawn(async move {
        let started = Instant::now();
        match drain_limit {
            Some(limit) => {
                timeout(limit, boot_sends).await.ok();
            }
            None => {
                boot_sends.await.ok();
            }
        }
        let mut resumed = Vec::new();
        for bot in &bots {
            resumed.extend(resume::schedule_resume_pending_sessions(&gateway, bot).await);
        }
        resume::tell_of_resumed(resumed.len());
        let resume_count = resumed.len();
        if resume_count > 0 {
            match drain_limit {
                Some(limit) => {
                    let remaining = limit.saturating_sub(started.elapsed());
                    if timeout(remaining, join_all(resumed)).await.is_err() {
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
                    let _ = join_all(resumed).await;
                }
            }
        }
        for bot in &bots {
            bot.let_messages_go();
        }
        for bot in &bots {
            queue::recover_native_sessions(&gateway, bot).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        super::tests::{Home, other_app::Other},
        *,
    };
    use crate::gateway::{capture_logs, rpc::tests::gateway};

    const MANNER: Manner = Manner {
        is_only_for_chats: false,
        replaces: false,
        is_forced: false,
    };

    /// `_start_handle_no_connections`: one text names all chat apps that did not start, and one that is connected keeps
    /// the gateway from the retry of the others.
    #[tokio::test]
    async fn one_text_names_each_app_that_did_not_start() {
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path()).await;
        let bots = Bots::of(&[&Telegram, &Other], folder.path(), MANNER);
        let said = |connected, are_retryable: &[bool]| {
            let failed: Vec<_> = bots.all().iter().cloned().zip(are_retryable).collect();
            let failed: Vec<_> = failed
                .into_iter()
                .map(|(bot, is_retryable)| (bot, Failure::for_test("no", *is_retryable)))
                .collect();
            let ((), log) = capture_logs(|| tell_of_failures(&gateway, 2, connected, &failed));
            let lines = log
                .lines()
                .filter_map(|line| line.split_once("gateway.run: "));
            lines
                .map(|(_, text)| text.to_owned())
                .collect::<Vec<_>>()
                .join("\n")
        };

        let none_adapter = "No adapter could be created for any of the 2 configured platform(s). Check that required dependencies are installed and credentials are set. Gateway will continue for cron job execution; platforms whose plugin may still register are queued for background retry.";
        assert_eq!(
            said(0, &[true, true]),
            format!(
                "Gateway started with no connected platforms — 2 platform(s) queued for retry: telegram: no; sms: no\n{none_adapter}"
            )
        );
        assert_eq!(
            said(0, &[false, true]),
            format!(
                "1 platform(s) fatally misconfigured and parked: telegram: no. Staying alive so retryable platforms can recover.\n\
                 Gateway started with no connected platforms — 1 platform(s) queued for retry: sms: no\n{none_adapter}"
            )
        );
        assert_eq!(
            said(0, &[false, false]),
            "2 configured platform(s) failed to start and are parked (fix the reported error, then `hermes gateway restart`): telegram: no; sms: no. The gateway is DEGRADED — it serves local clients and cron with no messaging platform."
        );
        assert_eq!(
            said(1, &[false]),
            "1 configured platform(s) failed to start and are parked (fix the reported error, then `hermes gateway restart`): telegram: no. The gateway is DEGRADED — it serves the remaining platform(s) with those unserved."
        );
        assert_eq!(said(1, &[true]), "");
    }

    /// Hermes reads the settings of all platforms at once, so a mistake in the settings of one starts none.
    #[test]
    fn a_mistake_in_the_settings_of_one_app_starts_none() {
        let sms = "platforms:\n  sms:\n    home_channel: {platform: sms}\n";
        let home = Home::of(&json!({"files": {"config.yaml": sms}}));
        let bots = Bots::of(&[&Telegram, &Other], &home.path(), MANNER);
        assert!(bots.all().is_empty());
        assert_eq!(bots.mistake(), Some("Sms"));
        assert!(bots.holds_the_gateway(false));
        assert!(!bots.holds_the_gateway(true));
    }

    /// Hermes has one environment and one `_busy_input_mode`, so what one app reads or changes counts for each one.
    #[test]
    fn each_app_takes_the_variables_and_the_mode_of_the_others() {
        let home = Home::of(&json!({"files": {".env": "HERMES_TIMEZONE=UTC\n"}}));
        let bots = Bots::of(&[&Telegram, &Other], &home.path(), MANNER);
        let writes = |zone: &str| home.write(&json!({".env": format!("HERMES_TIMEZONE={zone}\n")}));
        let all_have = |zone: &str| {
            let zones = bots.all.iter();
            let zones = zones.map(|bot| bot.live.variable("HERMES_TIMEZONE"));
            zones.eq([Some(zone.to_owned()), Some(zone.to_owned())])
        };
        writes("Asia/Kolkata");
        bots.read_variables().unwrap();
        assert!(all_have("Asia/Kolkata"));
        writes("Europe/Berlin");
        bots.prepare_for_busy().unwrap();
        assert!(all_have("Europe/Berlin"));
        bots.set_busy_mode(BusyMode::Steer);
        let modes = bots.all.iter().map(|bot| bot.live.now().busy.names()[0]);
        assert!(modes.eq(["steer", "steer"]));
    }
}
