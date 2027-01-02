//! Answers one message of a chat app: opens its chat, runs the turn, shows it while it grows and sends the answer.
//!
//! Ported from `gateway/run_turn.py`, `gateway/run_turn_runner.py` and `gateway/platforms/base.py` of Hermes Agent
//! v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    borrow::Cow,
    env, mem,
    path::Path,
    pin::pin,
    sync::{
        Arc, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use ferrmes_channels::{
    ChatKind, MessageEvent, Platform, ProcessingOutcome, Recipient, RelayChannel, SessionSource,
};
use ferrmes_file_tools::Attached;
use ferrmes_storage::{
    AdmissionError, AdmissionIntent, AdmissionRow, AdmissionStatus, ClaimOutcome, ExpectedHead,
    TurnOutcome,
};
use ferrmes_types::{SessionId as SavedId, StoredMessage, Wtf8};
use ferrmes_yaml::Yaml;
use futures_util::{FutureExt as _, future::join_all};
use serde_json::{Value, json};
use tokio::{
    sync::mpsc,
    task::{JoinError, JoinHandle, spawn_blocking},
    time::{MissedTickBehavior, interval, timeout},
};
use tracing::{debug, error, info, warn};

use super::{
    approvals::Asker,
    bot_loops,
    chats::{self, Chat, ChatError, Missing, Place},
    commands::about_route,
    connection::Connection,
    delivery::{Delivered, Delivery, LedgerBracket, notice_to, recipient, recipient_of_notice},
    display::{self, Display, LiveStatus, Switch, ToolMode},
    lanes,
    live::Moment,
    message,
    progress::{self, Bubble, Heartbeat, Hide, Traces, Way, Words},
    queue::{self, Preflight},
    reconcile,
    registry::{Command, Found, Line},
    relay::threads,
    resume::{self, Interruption},
    rooms::Room,
    runner::Bot,
    talk::{Ended, Run, Talk},
    task_card::{IsStopped, Step},
    telegram::{
        observed::OVERHEARD,
        topics::{self, Area},
    },
    typing::Typing,
    voices,
    waiting::{Waiter, cut},
    webhook,
    wording::{self, FooterFacts, GENERIC_FAILURE, Hider, MayBeSilent, Reader},
};
use crate::gateway::{
    Gateway, Refusal,
    active_sessions::Claim,
    agent::prompt::zone,
    ids::{SubmissionId, random_hex},
    media_extract::MediaPolicy,
    message_times::Clock,
    outbox::{Frame, Outbox},
    plugins::live_settings,
    root_of,
    session::{
        ClaimPauses, EndOfTurn, MessageOptions, NewMessage, OnTitle, Session, TurnAdmission, Work,
    },
    stream_consumer::{
        StreamConsumer, StreamConsumerConfig, StreamHandle, StreamOutcome, StreamingConfig,
        is_intentional_silence_response,
    },
    text::WireText,
};

const RUN: &str = "gateway.run";
const BASE: &str = "gateway.platforms.base";
/// The next model reads the note about the model of one turn in the history, so it gets this one too.
const END_OF_ONCE: &str = "[Note: the one-turn model override has ended. The temporary model no longer applies; use the current model and provider in your instructions.]";
pub(in crate::gateway) const AFTER_STOP: &str = "[System note: The user's previous session was stopped and suspended. This is a fresh conversation with no prior context.]";
const STOPPED_BEFORE: &str = "◐ Session reset after being stopped. Conversation history cleared.\nUse /resume to browse and restore a previous session.\n";
const TURN_ERROR: &str = "Sorry, I encountered an error.";
/// The stream gets this time to send its last part.
const TIME_TO_FINISH: Duration = Duration::from_secs(5);
const BETWEEN_LOOKS: Duration = Duration::from_secs(5);
const TIME_TO_DELETE: Duration = Duration::from_secs(10);
/// The failures that no retry repairs (`_HOLDING_FAILURE_REASONS`).
const ACCOUNT_FAILURES: [&str; 4] = ["billing", "billing_unverified", "auth", "auth_permanent"];

/// A turn that ended without an answer.
#[derive(Debug, thiserror::Error)]
enum TurnError {
    #[error("{0}")]
    Chat(#[from] ChatError),
    #[error("the chat refused the message: {0:?}")]
    Refused(Refusal),
    #[error("a part of the turn ended early: {0}")]
    Task(#[from] JoinError),
    #[error("the turn has no end")]
    NoEnd,
}

/// The files and settings that one turn goes by.
struct Look {
    now: Moment,
    yaml: Yaml,
    display: Arc<Display>,
    policy: MediaPolicy,
    pause: Duration,
    /// Puts the times before the messages of the people.
    clock: Option<Clock>,
}

impl Look {
    /// It reads files. Only a turn also reads `.env` again.
    fn of(gateway: &Gateway, bot: &Bot, source: &SessionSource, is_for_turn: bool) -> Self {
        if is_for_turn && let Err(problem) = gateway.bots.read_variables() {
            warn!(target: RUN, "Reading .env again failed: {problem}");
        }
        let now = bot.live_of(source).now();
        let home = gateway.home.path();
        let yaml = live_settings().all(home);
        let settings = yaml.to_json();
        let policy = MediaPolicy::from_config_and_env(
            yaml.get("gateway"),
            |name| now.variable(name).map(str::to_owned),
            home.to_owned(),
            root_of(home),
            env::home_dir(),
        );
        let zone = || {
            let variable = now.variable("HERMES_TIMEZONE").map(str::to_owned);
            zone(&yaml, variable).0
        };
        Self {
            clock: Clock::of(&settings, zone),
            pause: human_delay(&settings["human_delay"]),
            display: Arc::new(Display::new(settings, now.app)),
            now,
            yaml,
            policy,
        }
    }

    /// A time from `agent` in `config.yaml`, or else from the environment. `None`: no limit.
    fn time(&self, setting: &str, variable: &str, usual: Duration) -> Option<Duration> {
        let in_file = self.yaml.get("agent").and_then(|agent| agent.get(setting));
        let text = match in_file {
            Some(value) => Some(value.to_text()),
            None => self.now.variable(variable).map(str::to_owned),
        };
        let seconds = text.and_then(|text| Yaml::Text(text).to_float());
        let time = match seconds {
            Some(seconds) => Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX),
            None => usual,
        };
        Some(time).filter(|time| !time.is_zero())
    }

    fn silence(&self) -> Silence {
        Silence {
            warning: self.time(
                "gateway_timeout_warning",
                "HERMES_AGENT_TIMEOUT_WARNING",
                Duration::from_mins(15),
            ),
            limit: self.time(
                "gateway_timeout",
                "HERMES_AGENT_TIMEOUT",
                Duration::from_mins(30),
            ),
            is_warned: false,
        }
    }
}

/// Names the chat before this one to the model, in the apps whose channels live long
/// (`build_channel_continuity_note`).
fn about_before(entry: &Value, source: &SessionSource) -> String {
    let is_long_lived = [Platform::Slack, Platform::Discord].contains(&source.platform);
    let before = entry["prev_session_id"].as_str();
    let Some(before) = before.filter(|id| !id.is_empty()) else {
        return String::new();
    };
    if !is_long_lived || entry["reset_had_activity"] != true {
        return String::new();
    }
    let place = if source.thread_id.as_ref().is_some_and(|id| !id.is_empty()) {
        "thread"
    } else {
        "channel"
    };
    format!(
        "\n\n[System note: This {place} had an earlier ferrmes session (session_id: {before}) that was auto-reset. If the user refers to earlier work here, or the request depends on this {place}'s history, use the session_search tool to recall that prior session before acting — do not assume an unrelated recent session is the right context.]"
    )
}

/// How long a turn may do nothing.
struct Silence {
    warning: Option<Duration>,
    limit: Option<Duration>,
    is_warned: bool,
}

/// The turn did nothing for too long.
pub(in crate::gateway) struct GaveUp {
    pub(in crate::gateway) limit: Duration,
    pub(in crate::gateway) silent: Duration,
    pub(in crate::gateway) tool: Option<String>,
    pub(in crate::gateway) work: Work,
}

impl GaveUp {
    pub(in crate::gateway) fn log(&self, route: &str) {
        let (silent, limit, work) = (self.silent.as_secs(), self.limit.as_secs(), &self.work);
        error!(
            target: RUN,
            "Agent idle for {silent}s (timeout {limit}s) in session {route} | last_activity={} | iteration={}/{} | tool={}",
            work.last, work.calls, work.most, self.tool.as_deref().unwrap_or("none"),
        );
    }

    pub(in crate::gateway) fn text(&self) -> String {
        let (minutes, seconds) = (minutes(self.limit), self.silent.as_secs());
        let (last, iteration) = (&self.work.last, self.work.iteration());
        let reason = match &self.tool {
            Some(tool) => format!(
                "The agent appears stuck on tool `{tool}` ({seconds}s since last activity, {iteration})."
            ),
            None => format!(
                "Last activity: {last} ({seconds}s ago, {iteration}). The agent may have been waiting on an API response."
            ),
        };
        format!(
            "⏱️ Agent inactive for {minutes} min — no tool calls or API responses.\n{reason}\nTo increase the limit, set agent.gateway_timeout in config.yaml (value in seconds, 0 = no limit) and restart the gateway.\nTry again, or use /reset to start fresh."
        )
    }
}

const fn minutes(time: Duration) -> u64 {
    let minutes = time.as_secs() / 60;
    if minutes == 0 { 1 } else { minutes }
}

/// The pause between two parts of an answer (`_get_human_delay`).
fn human_delay(settings: &Value) -> Duration {
    const NATURAL: (u64, u64) = (800, 2500);
    let mode = settings["mode"]
        .as_str()
        .unwrap_or("off")
        .trim()
        .to_lowercase();
    let bound = |name: &str, usual: u64| {
        match &settings[name] {
        Value::Null => usual,
        value => value.as_u64().unwrap_or_else(|| {
            warn!(target: BASE, "human_delay.{name}={value} is not a non-negative integer; using {usual}");
            usual
        }),
    }
    };
    let (least, most) = match &*mode {
        "" | "off" | "false" => return Duration::ZERO,
        "natural" => NATURAL,
        "custom" => {
            let (least, most) = (bound("min_ms", NATURAL.0), bound("max_ms", NATURAL.1));
            if least > most {
                warn!(target: BASE, "human_delay.min_ms={least} is above max_ms={most}; using {}-{}", NATURAL.0, NATURAL.1);
                NATURAL
            } else {
                (least, most)
            }
        }
        other => {
            warn!(target: BASE, "human_delay.mode='{other}' is not off/natural/custom; using natural");
            NATURAL
        }
    };
    Duration::from_millis(fastrand::u64(least..=most))
}

/// One conversation while its messages get their answers.
#[derive(Clone)]
pub(super) struct Turns {
    pub(super) gateway: Arc<Gateway>,
    pub(super) bot: Arc<Bot>,
    pub(super) place: Place,
    pub(super) talk: Arc<Talk>,
}

/// A text that came too late for its turn. The sender of the turn waits for its answer too.
struct Late {
    event: MessageEvent,
    /// The message that the first of these turns answers.
    opener: MessageEvent,
    waiter: Option<Waiter>,
    /// The request of the turn, whose copies wait for this answer too.
    request: Option<String>,
}

/// Who gets the answer of a turn.
struct Receivers<'t> {
    /// The message that the answer quotes, if no other turn follows at once.
    opener: &'t MessageEvent,
    waiter: Option<&'t Waiter>,
    /// The same message can come again under this id, and its sender waits too.
    request: Option<&'t str>,
}

/// One step of [`Turns::drain`] after reading `session_admissions`.
enum DrainStep {
    Continue(Run, Option<Box<Late>>),
    Retry,
    Stop,
}

impl Turns {
    /// Drains durable `session_admissions` rows for this conversation in FIFO order.
    pub(super) async fn drain(
        self,
        channel: Arc<Connection>,
        current_run: Run,
        initial_owner: SavedId,
    ) {
        self.drain_with_late(channel, current_run, initial_owner, None)
            .await;
    }

    async fn drain_with_late(
        self,
        mut channel: Arc<Connection>,
        mut current_run: Run,
        initial_owner: SavedId,
        mut late: Option<Late>,
    ) {
        const MAX_CONSECUTIVE_RETRIES: usize = 8;
        let mut retries = 0;
        loop {
            if self.gateway.drain.is_cancelled() {
                if let Some(late) = late.take() {
                    self.keep_at_the_end(&channel, late.event).await;
                }
                warn!(
                    target: "gateway.session_authority",
                    "Session {initial_owner} paused: runtime_draining at _require_admission_open:338"
                );
                self.talk.finish_drain_aborted(current_run);
                return;
            }
            // A new connection takes the place of the one that the message came from.
            channel = self.bot.channel().unwrap_or(channel);
            if let Some(Late {
                event,
                opener,
                waiter,
                request,
            }) = late.take()
            {
                let Some(next_run) = self.advance(&channel, current_run, &event) else {
                    return;
                };
                current_run = next_run;
                retries = 0;
                let (unheard, _) = Box::pin(self.answer(
                    &channel,
                    current_run,
                    &event,
                    TurnAdmission::InternalNoLedger,
                    Receivers {
                        opener: &opener,
                        waiter: waiter.as_ref(),
                        request: request.as_deref(),
                    },
                ))
                .await;
                late = self.follows(current_run, &event, unheard, &opener, waiter, request);
                continue;
            }
            match Box::pin(self.drain_one_queued(&channel, current_run, &initial_owner)).await {
                DrainStep::Continue(next_run, next) => {
                    retries = 0;
                    current_run = next_run;
                    late = next.map(|late| *late);
                }
                DrainStep::Retry => {
                    retries += 1;
                    if retries >= MAX_CONSECUTIVE_RETRIES {
                        warn!(
                            target: RUN,
                            "{} drain for {} hit {retries} consecutive head-change retries; pausing drain",
                            channel.log_name(),
                            self.place.route
                        );
                        self.talk.finish_drain_aborted(current_run);
                        return;
                    }
                }
                DrainStep::Stop => return,
            }
        }
    }

    /// The message that the answer of a row of turns quotes. A correction through a relay takes its place
    /// (`_redirect_active_turn`). In the other chat apps, Hermes moves the anchor of a copy, and the answer does not see it.
    fn opened(&self, run: Run, event: &MessageEvent, opener: &MessageEvent) -> MessageEvent {
        let mut opener = opener.clone();
        let now = self.talk.answered(run);
        let now =
            now.filter(|now| now.source.relay.is_some() && now.message_id != event.message_id);
        if let Some(correction) = now {
            opener.message_id = correction.message_id;
        }
        opener
    }

    fn follows(
        &self,
        run: Run,
        event: &MessageEvent,
        unheard: Option<String>,
        opener: &MessageEvent,
        waiter: Option<Waiter>,
        mut request: Option<String>,
    ) -> Option<Late> {
        if unheard.is_none()
            && let Some(request) = request.take()
        {
            self.talk.waiting.end(&request);
        }
        let route = &self.place.route;
        let opener = self.opened(run, event, opener);
        let (event, goes_on) = self.talk.follows(run, event, unheard, route)?;
        let opener = if goes_on { opener } else { event.clone() };
        // A command answers its own sender.
        let waiter = waiter.filter(|_| Line::of(&event).is_none());
        Some(Late {
            event,
            opener,
            waiter,
            request,
        })
    }

    /// Starts the next turn. `None`: somebody stopped the conversation.
    fn advance(&self, channel: &Arc<Connection>, run: Run, event: &MessageEvent) -> Option<Run> {
        let next = self.talk.advance_drain(run, event)?;
        if self.talk.has_later() {
            let desk = &self.bot.desk;
            desk.go_on_with(Arc::clone(channel), Arc::clone(&self.talk));
        }
        Some(next)
    }

    /// Keeps what no turn takes any more, because the gateway ends.
    async fn keep_at_the_end(&self, channel: &Arc<Connection>, late: MessageEvent) {
        if Line::of(&late).is_some() {
            let route = &self.place.route;
            let restarts = self.gateway.ownership.wants_restart();
            let action = if restarts { "restart" } else { "shutdown" };
            info!(target: RUN, "Discarding pending follow-up for session {route} during gateway {action}");
            return;
        }
        let (gateway, bot) = (&self.gateway, &self.bot);
        let intent = AdmissionIntent::Queue;
        let sender = Some(&**channel);
        let kept = queue::admit_message(gateway, bot, &self.place, &late, sender, intent).await;
        if let Err(problem) = kept {
            warn!(target: RUN, "Persisting late {} carry-over at shutdown failed: {problem}", channel.log_name());
        }
    }

    /// Gives the conversation free, unless a message came in this moment.
    fn end_drain(&self, channel: &Arc<Connection>, run: Run) -> DrainStep {
        match self.talk.finish_drain_or_rescan(run) {
            Ended::Rescan => return DrainStep::Retry,
            Ended::Over => {}
            Ended::Command => {
                let desk = &self.bot.desk;
                desk.release(Arc::clone(channel), Arc::clone(&self.talk));
            }
        }
        DrainStep::Stop
    }

    async fn drain_one_queued(
        &self,
        channel: &Arc<Connection>,
        current_run: Run,
        initial_owner: &SavedId,
    ) -> DrainStep {
        self.talk.clear_rescan(current_run);
        let owner = self.current_owner(initial_owner).await;
        let _ = queue::settle_unknown_chat_turns(&self.gateway, &self.bot, &owner).await;
        let Some((head, event)) = self.next_ready_head(current_run, &owner).await else {
            return self.end_drain(channel, current_run);
        };
        if !self.talk.is_current(current_run) || self.gateway.drain.is_cancelled() {
            self.talk.finish_drain_aborted(current_run);
            return DrainStep::Stop;
        }
        if let Some(older) = self.talk.orphan_before(&event, &self.place.route) {
            let late = Late {
                opener: older.clone(),
                event: older,
                waiter: None,
                request: None,
            };
            return DrainStep::Continue(current_run, Some(Box::new(late)));
        }
        self.claim_and_run_head(channel, current_run, &owner, &head.admission_id, event)
            .await
    }

    async fn next_ready_head(
        &self,
        current_run: Run,
        owner: &SavedId,
    ) -> Option<(ferrmes_storage::AdmissionRow, MessageEvent)> {
        let mut conflicted = None;
        loop {
            let owner_q = owner.clone();
            let rows = match self
                .gateway
                .storage
                .read(move |reader| reader.list_session_admissions(&owner_q, true))
                .await
            {
                Ok(rows) => rows,
                Err(problem) => {
                    warn!(target: RUN, "Reading pending {} admissions failed: {problem}", self.bot.live.app.log_name());
                    self.talk.finish_drain_aborted(current_run);
                    return None;
                }
            };
            if rows
                .iter()
                .any(|row| row.status == AdmissionStatus::Unknown)
            {
                for row in &rows {
                    self.refuse(row, || None);
                }
                self.talk.finish_drain_aborted(current_run);
                return None;
            }
            let Some(head) = queue::select_fifo_head(&rows) else {
                self.talk.waiting.goes_on();
                return None;
            };
            if !queue::is_self_settling_chat_turn(head) {
                return None;
            }
            let head = head.clone();
            let checked =
                queue::preflight_head(&self.gateway, &self.bot, &self.place, owner, &head);
            let (reason, check) = match checked.await {
                Preflight::Ready(event) => return Some((head, *event)),
                Preflight::RouteMoved => {
                    // The route can move during the check, so only the second conflict counts (`_claim_with_retry`).
                    if conflicted.as_ref() != Some(&head.admission_id) {
                        conflicted = Some(head.admission_id);
                        continue;
                    }
                    if queue::cancel_fenced_admission(&self.gateway, &head.admission_id).await {
                        self.refuse(&head, || {
                            Some("⚠️ ferrmes did not answer this message (admission_conflict): the conversation it was queued for moved, so it was dropped. Send it again to continue.".to_owned())
                        });
                        continue;
                    }
                    (queue::CONFLICT, String::new())
                }
                Preflight::Unauthorized => {
                    ("permission_denied", "[user_not_authorized]".to_owned())
                }
                Preflight::BrokenMedia(problem) => {
                    ("storage_unavailable", format!(", caused by {problem}"))
                }
                Preflight::Paused(reason) => (reason, String::new()),
            };
            warn!(target: "gateway.session_authority", "Session {owner} paused: {reason}{check}");
            // The messages stay queued, but nobody waits for them any longer (`_pause`).
            for row in &rows {
                self.refuse(row, || {
                    self.talk.waiting.may_tell().then(|| format!(
                        "⏸️ This conversation is paused: a queued message could not be re-authorized ({reason}). Your message is saved but will not be answered here. Send /reset to start a fresh conversation, or ask the operator to resume this one."
                    ))
                });
            }
            return None;
        }
    }

    pub(super) const fn answer_to<'a>(
        &'a self,
        channel: &'a Arc<Connection>,
        event: &'a MessageEvent,
    ) -> Answer<'a> {
        Answer {
            gateway: &self.gateway,
            bot: &self.bot,
            channel,
            place: &self.place,
            event,
        }
    }

    /// The senders of the message wait no longer, and read why.
    fn refuse(&self, row: &AdmissionRow, text: impl Fn() -> Option<String>) {
        self.bot.desk.deliveries.give_up(&row.admission_id);
        let waiting = &self.talk.waiting;
        let waiter = waiting.take(&row.request_id);
        for waiter in waiter.into_iter().chain(waiting.end(&row.request_id)) {
            self.refuse_one(waiter, &text);
        }
    }

    fn refuse_one(&self, waiter: Waiter, text: impl Fn() -> Option<String>) {
        let token = waiter.channel.waiters.token();
        if waiter.has_ended() {
            return;
        }
        let text = text();
        let turns = self.clone();
        self.bot.desk.spawn(async move {
            let _token = token;
            tokio::select! {
                biased;
                () = cut(Some(&waiter)) => if waiter.is_first { waiter.end().await },
                () = waiter.refuse(&turns, text) => (),
            }
        });
    }

    async fn claim_and_run_head(
        &self,
        channel: &Arc<Connection>,
        current_run: Run,
        owner: &SavedId,
        expected_admission: &str,
        event: MessageEvent,
    ) -> DrainStep {
        let epoch: i64 = self.gateway.identity.epoch.into();
        let (storage, drain) = (&self.gateway.storage, &self.gateway.drain);
        let mut pauses = ClaimPauses::default();
        let claim = loop {
            let (owner_claim, expected_id) = (owner.clone(), expected_admission.to_owned());
            let claim = storage.write(move |store| {
                let head = ExpectedHead::Admission(&expected_id);
                match store.claim_session_input(epoch, &owner_claim, head) {
                    Err(AdmissionError::Store(problem)) => Err(problem),
                    claim => Ok(claim),
                }
            });
            let claim = claim.await;
            // The message waits while the file does not take the change, until the gateway stops.
            let Err(problem) = &claim else { break claim };
            let error = problem.repr().filter(|_| problem.can_pass());
            let Some(error) = error.filter(|_| !drain.is_cancelled()) else {
                break claim;
            };
            let pause = pauses.after(owner.as_str(), &error, problem.is_disk_full());
            if timeout(pause, drain.cancelled()).await.is_ok() {
                break claim;
            }
        };
        let claimed = match claim {
            Ok(Ok(ClaimOutcome::Claimed(row))) => *row,
            Ok(Ok(ClaimOutcome::HeadChanged)) => return DrainStep::Retry,
            Ok(Ok(ClaimOutcome::Empty | ClaimOutcome::Busy)) => {
                return self.end_drain(channel, current_run);
            }
            Ok(Err(AdmissionError::UnknownExecution)) => {
                if queue::settle_unknown_chat_turns(&self.gateway, &self.bot, owner).await {
                    return DrainStep::Retry;
                }
                self.talk.finish_drain_aborted(current_run);
                return DrainStep::Stop;
            }
            Ok(Err(err)) => {
                warn!(target: RUN, "Claiming {} admission {expected_admission} failed: {err}", channel.log_name());
                self.talk.finish_drain_aborted(current_run);
                return DrainStep::Stop;
            }
            Err(err) => {
                warn!(target: RUN, "Claiming {} admission {expected_admission} failed: {err}", channel.log_name());
                self.talk.finish_drain_aborted(current_run);
                return DrainStep::Stop;
            }
        };
        let request = claimed.request_id;
        let waiter = self.talk.waiting.begin(&request);
        self.talk.waiting.goes_on();
        let admission_id = claimed.admission_id;
        let generation = claimed.generation.unwrap_or(1);
        let Some(next_run) = self.advance(channel, current_run, &event) else {
            self.talk.waiting.end(&request);
            queue::settle_claimed_fallback(
                &self.gateway,
                &admission_id,
                generation,
                TurnOutcome::Interrupted,
            )
            .await;
            let _ = queue::release_admission_media(&self.gateway, &admission_id).await;
            webhook::end(&self.gateway, &self.bot, &admission_id).await;
            return DrainStep::Stop;
        };
        self.talk.waiting.mark().await;
        let (unheard, settled_by_session) = Box::pin(self.answer(
            channel,
            next_run,
            &event,
            TurnAdmission::PreClaimed {
                admission_id: admission_id.clone(),
                generation,
            },
            Receivers {
                opener: &event,
                waiter: waiter.as_ref(),
                request: Some(&request),
            },
        ))
        .await;
        if !settled_by_session {
            let outcome = if !self.talk.is_current(next_run) || self.gateway.drain.is_cancelled() {
                TurnOutcome::Interrupted
            } else {
                TurnOutcome::Failed
            };
            queue::settle_claimed_fallback(&self.gateway, &admission_id, generation, outcome).await;
        }
        let _ = queue::release_admission_media(&self.gateway, &admission_id).await;
        webhook::end(&self.gateway, &self.bot, &admission_id).await;
        let late = self.follows(next_run, &event, unheard, &event, waiter, Some(request));
        DrainStep::Continue(next_run, late.map(Box::new))
    }

    /// Runs a single internal synthetic turn (such as `resume_pending` auto-resume) without
    /// writing a row to `session_admissions`. If queued messages or late steers arrived while it
    /// ran, hands off directly into `drain_with_late` so nothing is stranded.
    pub(super) async fn run_internal(
        self,
        channel: Arc<Connection>,
        run: Run,
        event: MessageEvent,
    ) {
        let channel = self.bot.channel().unwrap_or(channel);
        let waiter = Waiter {
            channel: Arc::clone(&channel),
            event: event.clone(),
            is_first: true,
            is_marked: false,
        };
        let (unheard, _) = Box::pin(self.answer(
            &channel,
            run,
            &event,
            TurnAdmission::InternalNoLedger,
            Receivers {
                opener: &event,
                waiter: Some(&waiter),
                request: None,
            },
        ))
        .await;
        let late = self.follows(run, &event, unheard, &event, Some(waiter), None);
        if self.talk.end_internal_or_drain(run, late.is_some()) {
            if let Ok(Some(entry)) = chats::entry(&self.gateway, &self.place).await
                && let Some(sid) = entry["session_id"]
                    .as_str()
                    .and_then(|id| SavedId::new(id).ok())
                && let Ok(owner) = self
                    .gateway
                    .storage
                    .read(move |reader| reader.logical_owner(&sid))
                    .await
            {
                self.drain_with_late(channel, run, owner, late).await;
                return;
            }
            self.talk.finish_drain_aborted(run);
        }
    }

    async fn current_owner(&self, fallback: &SavedId) -> SavedId {
        let Ok(Some(entry)) = chats::entry(&self.gateway, &self.place).await else {
            return fallback.clone();
        };
        let Some(sid) = entry["session_id"]
            .as_str()
            .and_then(|id| SavedId::new(id).ok())
        else {
            return fallback.clone();
        };
        self.gateway
            .storage
            .read(move |reader| reader.logical_owner(&sid))
            .await
            .unwrap_or_else(|_| fallback.clone())
    }

    /// Returns what the person said to the turn too late, and whether `Session::end_turn` settled
    /// the admission.
    ///
    /// The turn goes on when the connection of its `waiter` ends, but the chat gets no answer
    /// (`cancel_background_tasks` ends only the wait of the adapter). Without a waiter, the answer goes through the
    /// connection of now.
    async fn answer(
        &self,
        channel: &Arc<Connection>,
        run: Run,
        event: &MessageEvent,
        admission: TurnAdmission,
        receivers: Receivers<'_>,
    ) -> (Option<String>, bool) {
        let Receivers {
            opener,
            waiter,
            request,
        } = receivers;
        // The token comes before the look, so an end of the connection waits for this turn or is seen here.
        let token = waiter.map(|waiter| waiter.channel.waiters.token());
        let living = waiter.filter(|waiter| !waiter.has_ended());
        let token = token.filter(|_| living.is_some());
        let is_hidden = waiter.is_some_and(|waiter| waiter.is_first) && living.is_none();
        let (to, of_turn) = (recipient(event), recipient_of_notice(event));
        let shows_typing = !is_hidden && self.bot.live.profile().typing_indicator;
        let typing = Typing::start(Arc::clone(channel), to, shows_typing);
        if !is_hidden && !waiter.is_some_and(|waiter| waiter.is_marked) {
            channel.on_processing_start(event).await;
        }
        let turn = OneTurn {
            all: self,
            channel,
            to: &of_turn,
            run,
            event,
            admission,
            opener,
            waiter,
            request,
            typing: &typing,
            is_once: AtomicBool::new(false),
            has_told_end: AtomicBool::new(is_hidden),
        };
        let mut work = Box::pin(turn.work());
        let done = tokio::select! {
            biased;
            () = cut(living) => {
                typing.stop().await;
                if let Some(waiter) = living.filter(|_| !turn.has_told_end.swap(true, Relaxed)) {
                    waiter.end().await;
                }
                drop(token);
                work.await
            }
            done = &mut work => done,
        };
        let (outcome, unheard, settled) = match done {
            Ok(done) => done,
            Err(problem) => {
                turn.stop_typing().await;
                turn.tell_end(ProcessingOutcome::Failure).await;
                error!(target: BASE, "[{}] Error handling message: {problem}", channel.log_name());
                self.talk.has_worked(run, false);
                if self.talk.is_current(run) {
                    if !turn.is_cut() {
                        tell_of_error(&self.gateway, &self.bot, channel, event).await;
                    }
                    for copy in turn.copies() {
                        tell_of_error(&self.gateway, &self.bot, &copy.channel, &copy.event).await;
                    }
                }
                (ProcessingOutcome::Failure, None, false)
            }
        };
        turn.tell_end(outcome).await;
        typing.stop().await;
        (unheard, settled)
    }
}

/// The answer to a message that starts no turn.
pub(super) struct Answer<'a> {
    pub(super) gateway: &'a Arc<Gateway>,
    pub(super) bot: &'a Arc<Bot>,
    pub(super) channel: &'a Arc<Connection>,
    pub(super) place: &'a Place,
    pub(super) event: &'a MessageEvent,
}

impl Answer<'_> {
    /// It goes the way of the answer of a turn, with the files that it names (`_process_message_in_task`).
    pub(super) async fn send(&self, text: &str) -> ProcessingOutcome {
        self.send_as(text, is_ephemeral(self.event)).await
    }

    /// `is_ephemeral`: no later start of the gateway sends this text again.
    pub(super) async fn send_as(&self, text: &str, is_ephemeral: bool) -> ProcessingOutcome {
        let (gateway, bot) = (Arc::clone(self.gateway), Arc::clone(self.bot));
        let source = self.event.source.clone();
        let look = spawn_blocking(move || Look::of(&gateway, &bot, &source, false));
        let look = match look.await {
            Ok(look) => look,
            Err(problem) => {
                error!(target: BASE, "[{}] Error handling message: {problem}", self.channel.log_name());
                return ProcessingOutcome::Failure;
            }
        };
        let mut delivery = Delivery {
            channel: self.channel,
            to: recipient(self.event),
            policy: &look.policy,
            gateway: self.gateway,
            place: self.place,
            shows_warnings: look.display.shows_warnings(),
            pause: look.pause,
            ledger: Some(LedgerBracket {
                gateway: self.gateway,
                bot: self.bot,
                yaml: &look.yaml,
                route: &self.place.route,
                scope: &self.place.scope,
                event: self.event,
                is_ephemeral,
                turn_token: None,
            }),
        };
        let delivered = delivery.send(text, "", false, is_ephemeral, false).await;
        outcome_of(delivered, text)
    }
}

/// The commands with an `EphemeralReply` in Hermes. The path of a file in such an answer is only text.
fn is_ephemeral(event: &MessageEvent) -> bool {
    use Command::{Busy, New, Stop, Yolo};
    let line = Line::of(event);
    let found = line.map(|line| line.find());
    matches!(found, Some(Found::Command(New | Stop | Yolo | Busy)))
}

/// Tells the chat that its message failed.
pub(super) async fn tell_of_error(
    gateway: &Gateway,
    bot: &Bot,
    channel: &Connection,
    event: &MessageEvent,
) {
    let settings = live_settings().all(gateway.home.path()).to_json();
    let text = if Display::new(settings, bot.live_of(&event.source).app).shows_warnings() {
        GENERIC_FAILURE
    } else {
        TURN_ERROR
    };
    // It quotes no message.
    let to = Recipient {
        reply_to: None,
        ..recipient(event)
    };
    if let Err(problem) = channel.send(&to, text).await {
        error!(target: BASE, "[{}] Failed to send error notification to user: {}", channel.log_name(), problem.text);
    }
}

async fn say(channel: &Connection, to: &Recipient, text: &str) {
    if let Err(problem) = channel.send(to, text).await {
        warn!(target: RUN, "{} notice failed: {}", channel.log_name(), problem.text);
    }
}

struct OneTurn<'t> {
    all: &'t Turns,
    channel: &'t Arc<Connection>,
    to: &'t Recipient,
    run: Run,
    event: &'t MessageEvent,
    admission: TurnAdmission,
    /// The message that the answer quotes, if no other turn follows at once.
    opener: &'t MessageEvent,
    waiter: Option<&'t Waiter>,
    /// The same message can come again under this id, and its sender waits too.
    request: Option<&'t str>,
    typing: &'t Typing,
    /// Whether the model is only for this turn.
    is_once: AtomicBool,
    /// Whether the sender sees already how the turn ended, or must not see it.
    has_told_end: AtomicBool,
}

/// A text that grows in the chat.
struct Growing {
    handle: StreamHandle,
    task: JoinHandle<StreamOutcome>,
    takes_parts: bool,
}

impl OneTurn<'_> {
    async fn work(&self) -> Result<(ProcessingOutcome, Option<String>, bool), TurnError> {
        if let Err(refusal) = self.take_slot().await {
            self.all.talk.has_worked(self.run, false);
            let is_settled = self.complete_without_a_turn().await;
            let mut outcome = ProcessingOutcome::Success;
            if !self.is_cut() {
                if self.is_relayed() {
                    self.typing.stop().await;
                }
                let answer = self.all.answer_to(self.channel, self.event);
                outcome = Box::pin(answer.send(&refusal)).await;
            }
            for copy in self.copies() {
                let answer = self.all.answer_to(&copy.channel, &copy.event);
                Box::pin(answer.send(&refusal)).await;
            }
            return Ok((outcome, None, is_settled));
        }
        let gateway = &self.all.gateway;
        let look = {
            let (gateway, bot) = (Arc::clone(gateway), Arc::clone(&self.all.bot));
            let source = self.event.source.clone();
            spawn_blocking(move || Look::of(&gateway, &bot, &source, true)).await?
        };
        let source = &self.event.source;
        let floor = self.all.talk.floor.lock().await;
        let place = &self.all.place;
        if let Area::Topic(topic) = Area::of(gateway, source).await {
            topics::follow(gateway, place, source, topic).await;
        }
        if chats::forget_model_after_stop(gateway, place).await {
            self.all.talk.start_over();
        }
        let talk = &self.all.talk;
        self.is_once
            .store(talk.choices().is_for_one_turn(), Relaxed);
        let chat = chats::open(gateway, &look.now, talk, place, source).await;
        talk.choices().end_turn();
        if chat.is_err() {
            self.end_once();
        }
        let chat = chat?;
        if !self.all.talk.has_opened(self.run, &chat.session) {
            return Ok((ProcessingOutcome::Cancelled, None, false));
        }
        self.all.talk.has_new_model.store(false, Relaxed);
        let mut turn_token = self.mark_turn_active().await;
        let outcome = Box::pin(self.work_with_chat(&chat, &look, floor, &mut turn_token)).await;
        if let Some(token) = turn_token.take() {
            self.release_turn_active(token).await;
        }
        outcome
    }

    async fn work_with_chat(
        &self,
        chat: &Chat,
        look: &Look,
        floor: tokio::sync::MutexGuard<'_, ()>,
        turn_token: &mut Option<String>,
    ) -> Result<(ProcessingOutcome, Option<String>, bool), TurnError> {
        let began = Instant::now();
        if let Some(Missing {
            provider, problem, ..
        }) = &chat.missing
        {
            warn!(target: RUN, "Session /model override provider {provider} unavailable: {problem}");
        }
        self.complete_chat_app(look, chat);
        if chat.entry["was_auto_reset"] == true {
            self.start_after_stop(look, chat).await;
        }
        if chat.is_empty && self.is_for_people() {
            self.offer_a_home(look).await;
        }
        let Some(attached) = self.attach(look, &chat.session).await else {
            self.all.talk.forget_note(AFTER_STOP);
            self.end_once();
            let is_settled = self.complete_without_a_turn().await;
            return Ok((ProcessingOutcome::Success, None, is_settled));
        };
        let raw_messages = self.load_raw_messages(chat).await;
        let traces = Traces::default();
        let bubble = self.bubble(look, &traces);
        let growing = self.grow(look, bubble.as_ref());
        let message = self
            .new_message(look, &attached, chat, raw_messages.as_deref())
            .await;
        let mut end = self
            .run_in(look, chat, message, growing.as_ref(), bubble, &traces)
            .await?;
        drop(floor);
        let shown = match growing {
            Some(growing) => self.finish_growing(growing, &end).await,
            None => None,
        };
        let is_first = raw_messages.is_none_or(|messages| messages.is_empty());
        self.note(chat, &end, is_first).await;
        self.all.talk.has_worked(self.run, end.unheard.is_some());
        let deliver = self.deliver(
            chat,
            look,
            &end,
            shown.as_ref(),
            began.elapsed(),
            turn_token,
        );
        let (outcome, is_answered) = Box::pin(deliver).await;
        if look.display.is_on(Switch::CleansUp) && !end.is_failed && !self.is_cut() {
            self.remove(&traces).await;
        }
        self.settle(look, &end, is_answered);
        Ok((outcome, end.unheard.take(), end.admission_settled))
    }

    async fn mark_turn_active(&self) -> Option<String> {
        let key = self.all.place.route.clone();
        let scope = self.all.place.scope.clone();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        match self
            .all
            .gateway
            .storage
            .write(move |store| store.mark_turn_active(&key, &scope, now))
            .await
        {
            Ok(token) => token,
            Err(problem) => {
                debug!(target: RUN, "mark_turn_active failed for {}: {problem}", self.all.place.route);
                None
            }
        }
    }

    async fn release_turn_active(&self, token: String) {
        let key = self.all.place.route.clone();
        let scope = self.all.place.scope.clone();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        if let Err(problem) = self
            .all
            .gateway
            .storage
            .write(move |store| store.clear_turn_active(&key, &scope, &token, now))
            .await
        {
            debug!(target: RUN, "clear_turn_active failed for {}: {problem}", self.all.place.route);
        }
    }

    async fn load_raw_messages(&self, chat: &Chat) -> Option<Vec<StoredMessage>> {
        let sid = saved_id(chat)?;
        self.all
            .gateway
            .storage
            .read(move |reader| reader.active_messages(&sid))
            .await
            .ok()
            .flatten()
    }

    /// The model of one turn is over without a turn.
    fn end_once(&self) {
        if self.is_once.load(Relaxed) {
            let note = self.all.talk.note.lock();
            *note.unwrap_or_else(PoisonError::into_inner) = Some(END_OF_ONCE.to_owned());
        }
    }

    /// Ends a message whose refusal is its answer. For Hermes it is a completed one. Returns whether it did.
    async fn complete_without_a_turn(&self) -> bool {
        let TurnAdmission::PreClaimed {
            admission_id,
            generation,
        } = &self.admission
        else {
            return false;
        };
        let is_current = self.all.talk.is_current(self.run);
        if is_current {
            let (gateway, outcome) = (&self.all.gateway, TurnOutcome::Completed);
            queue::settle_claimed_fallback(gateway, admission_id, *generation, outcome).await;
        }
        is_current
    }

    /// The files that the person names in the message (`_expand_inbound_context_references`). `None`: they are too large,
    /// so the model does not get the message.
    async fn attach(&self, look: &Look, session: &Session) -> Option<String> {
        let Some(text) = message::with_references(self.event) else {
            return Some(String::new());
        };
        let folder = chats::folder_of(&look.now).unwrap_or_else(|| "~".to_owned());
        let agent = &self.all.gateway.agent;
        let attached = match session.window() {
            Ok(window) => agent.attach(text.to_owned(), folder, window).await,
            Err(problem) => Err(problem.to_owned()),
        };
        match attached {
            Ok(Attached::Nothing) => Some(String::new()),
            Ok(Attached::Text(text)) => Some(text),
            Ok(Attached::Refused(refusal)) => {
                // Hermes gives no thread, also in a topic.
                let to = Recipient::chat(&self.event.source.chat_id);
                if !self.is_for_bot() && !self.is_cut() {
                    say(self.channel, &to, &refusal).await;
                }
                None
            }
            Err(problem) => {
                warn!(target: "gateway.session_context_refs", "@ context reference expansion failed: {problem}");
                Some(String::new())
            }
        }
    }

    /// Takes a place among the turns of all chats, or says why there is none.
    async fn take_slot(&self) -> Result<(), String> {
        let Turns {
            gateway,
            place,
            talk,
            ..
        } = self.all;
        if !talk.needs_slot(self.run) {
            return Ok(());
        }
        let source = &self.event.source;
        let claim = Claim {
            route: place.route.clone(),
            platform: source.platform.as_str().to_owned(),
            chat_id: source.chat_id.clone(),
            user_id: source.user_id.clone().unwrap_or_default(),
        };
        talk.take_slot(self.run, gateway.active.claim(claim).await?);
        Ok(())
    }

    /// Deletes the messages that told of the work.
    async fn remove(&self, traces: &Traces) {
        let ids = mem::take(&mut *traces.lock().unwrap_or_else(PoisonError::into_inner));
        let chat = &self.to.chat_id;
        let delete = async |id: &String| {
            let deleted = timeout(TIME_TO_DELETE, self.channel.delete_message(chat, id)).await;
            deleted.is_ok_and(|deleted| deleted)
        };
        let deleted = join_all(ids.iter().map(delete)).await;
        let failed = deleted.iter().filter(|is_deleted| !**is_deleted).count();
        if failed > 0 {
            info!(target: RUN, "Temp bubble cleanup for session {}: {failed} of {} deletes failed", self.all.place.route, ids.len());
        }
    }

    /// Whether the connection ended that the sender waits at.
    fn is_cut(&self) -> bool {
        self.waiter.is_some_and(Waiter::has_ended)
    }

    fn is_for_bot(&self) -> bool {
        self.event.source.is_bot
    }

    fn is_for_people(&self) -> bool {
        self.all.bot.live.app.is_for_people()
    }

    fn hider(&self, keeps_phone_numbers: bool) -> Hider<'_> {
        let agent = &self.all.gateway.agent;
        Hider {
            redactor: agent.redactor(),
            known: agent.known_secrets(),
            keeps_phone_numbers,
            keeps_all: !self.is_for_people(),
        }
    }

    /// Whether a relay brought the message. A turn that goes on after a restart takes the usual way also there.
    fn is_relayed(&self) -> bool {
        let is_new = !matches!(self.admission, TurnAdmission::InternalNoLedger);
        self.event.source.relay.is_some() && is_new
    }

    /// The place of the questions and the notices of the running turn.
    fn place(&self) -> Recipient {
        lanes::of_turn(self.event, self.channel)
    }

    /// Takes the line "typing…" away at the end of the work, in the thread of the turn (`_hmwa_stop_typing_for_turn`).
    async fn stop_typing(&self) {
        let channel = self.all.bot.channel();
        let channel = channel.as_ref().unwrap_or(self.channel);
        let place = channel.typing_place(recipient_of_notice(&self.answered()));
        channel.stop_typing(&place).await;
    }

    /// The message of this turn, with what the texts that joined the turn changed.
    fn answered(&self) -> Cow<'_, MessageEvent> {
        let now = self.all.talk.answered(self.run);
        now.map_or(Cow::Borrowed(self.event), Cow::Owned)
    }

    /// What the chat sees when the model is done and the answer is not there yet. A message through a relay shows now that
    /// its turn went wrong, and not first after the words about it (`producer_turn`).
    async fn end_work(&self, end: &EndOfTurn) {
        if self.is_cut() {
            return;
        }
        self.stop_typing().await;
        if self.is_relayed() {
            self.typing.stop().await;
            let outcome = outcome_without_an_answer(end);
            if outcome != ProcessingOutcome::Success {
                self.tell_end(outcome).await;
            }
        }
    }

    /// Marks the message with the end of its turn, once. The line "typing…" of a message through a relay stops before,
    /// because nothing shows after such a turn (`_Bracket.close`).
    async fn tell_end(&self, outcome: ProcessingOutcome) {
        if self.has_told_end.swap(true, Relaxed) {
            return;
        }
        if self.is_relayed() {
            self.typing.stop().await;
        }
        self.channel
            // Hermes keeps an answer that grew on a copy of the event (`_streamed_final_response`), so the app gets none.
            .on_processing_complete(self.event, outcome, None)
            .await;
        if !self.is_relayed() {
            self.typing.finish().await;
        }
    }

    fn is_current(&self) -> impl Fn() -> bool + Send + Sync + 'static {
        let (talk, run) = (Arc::clone(&self.all.talk), self.run);
        move || talk.is_current(run)
    }

    /// Adds what the chat has from this message: its text for the channel, and who wrote it.
    fn complete_chat_app(&self, look: &Look, chat: &Chat) {
        let all = self.all;
        let source = &self.event.source;
        let mut app = chats::chat_app(&all.gateway, &look.now, &all.place, source, &chat.entry);
        let prompt = self.event.channel_prompt.as_deref();
        if let Some(prompt) = prompt.filter(|prompt| !prompt.trim().is_empty()) {
            app.context = format!("{}\n\n{prompt}", app.context);
        }
        if let Some(id) = &self.event.user_id {
            app.actor_id.clone_from(id);
            app.actor_name = self.event.user_name.clone().unwrap_or_default();
        }
        app.separates_overheard = prompt.is_some_and(|prompt| prompt.contains(OVERHEARD));
        app.inbound = Some(message::inbound(self.event));
        app.words = Some(self.event.text.clone()).filter(|text| !text.is_empty());
        app.on_title = Some(self.on_title(look));
        app.clock.clone_from(&look.clock);
        chat.session.set_chat_app(app);
    }

    /// A topic or a thread gets the title that the model found for its chat.
    fn on_title(&self, look: &Look) -> OnTitle {
        let (gateway, bot) = (Arc::clone(&self.all.gateway), Arc::clone(&self.all.bot));
        let source = self.event.source.clone();
        let limit = look.silence().limit.unwrap_or(Duration::from_mins(30));
        OnTitle(Arc::new(move |chat, title| {
            let (gateway, of_rename) = (Arc::clone(&gateway), Arc::clone(&bot));
            let source = source.clone();
            if source.platform == Platform::Discord {
                bot.spawn_until_stop(threads::rename(of_rename, source, title, limit));
                return;
            }
            bot.desk
                .spawn(topics::rename(gateway, of_rename, source, chat, title));
        }))
    }

    /// Says once in a new chat that a home channel is missing. A person who cannot set one does not read it.
    async fn offer_a_home(&self, look: &Look) {
        let source = &self.event.source;
        let has_home = look.now.profile.home_channel.is_some()
            || look
                .now
                .variable(look.now.app.home_variable())
                .is_some_and(|id| !id.trim().is_empty());
        let user = source.user_id.as_deref().unwrap_or_default();
        let can_set = self
            .all
            .bot
            .access
            .commands(source)
            .is_ok_and(|policy| policy.can_run(user, "sethome"));
        if has_home || !can_set || self.is_for_bot() {
            return;
        }
        // All commands of Slack go through `/hermes`.
        let command = if source.platform == Platform::Slack {
            "/hermes sethome"
        } else {
            "/sethome"
        };
        let text = format!(
            "📬 No home channel is set for {}. A home channel is where ferrmes delivers cron job results and cross-platform messages.\n\nType {command} to make this chat your home channel, or ignore to skip.",
            source.platform.log_name()
        );
        say(self.channel, &notice_to(source, None), &text).await;
    }

    /// Tells the model and the person that a new chat replaced the one that the person stopped.
    async fn start_after_stop(&self, look: &Look, chat: &Chat) {
        let all = self.all;
        let (gateway, place) = (&all.gateway, &all.place);
        gateway.agent.approvals().clear_session(&place.route);
        let told = chats::change_entry(gateway, place, |entry| {
            entry.insert("was_auto_reset".to_owned(), false.into());
            entry.insert("auto_reset_reason".to_owned(), Value::Null);
        });
        if let Err(problem) = told.await {
            warn!(target: "gateway.session", "Session store save failed: {}", problem.log_message());
        }
        let talk = &all.talk;
        let about_before = about_before(&chat.entry, &self.event.source);
        let note = Some(AFTER_STOP.to_owned() + &about_before);
        *talk.note.lock().unwrap_or_else(PoisonError::into_inner) = note;
        if self.is_for_bot() {
            return;
        }
        let room = Room::of(&look.now.choices.settings, &self.event.source);
        let route = chats::route_for(gateway, &room.into()).await;
        let about = route.map_or_default(|route| format!("\n\n{}", about_route(&route)));
        let text = format!("{STOPPED_BEFORE}{about}");
        say(self.channel, &notice_to(&self.event.source, None), &text).await;
    }

    /// Starts the text that grows in the chat, if the settings want one.
    fn grow(&self, look: &Look, bubble: Option<&Bubble>) -> Option<Growing> {
        let settings = StreamingConfig::from_yaml(look.yaml.get("streaming"));
        let display = &look.display;
        let takes_parts = settings.enabled_for_platform(Some(&look.yaml), look.now.app.name())
            && !display.is_on(Switch::ShowsReasoning);
        let takes_comments =
            display.is_on(Switch::ShowsComments) && !self.is_for_bot() && self.is_for_people();
        if !takes_parts && !takes_comments {
            return None;
        }
        let source = &self.event.source;
        let mut settings =
            StreamConsumerConfig::from_streaming(&settings, source.platform, source.chat_kind);
        settings.keeps_phone_numbers = look.display.keeps_phone_numbers();
        let agent = &self.all.gateway.agent;
        let to = Recipient {
            reply_to: self.to.reply_to.clone(),
            ..self.place()
        };
        let (consumer, handle) = StreamConsumer::new(
            Arc::clone(self.channel),
            to,
            settings,
            Arc::clone(agent.redactor()),
            Arc::clone(agent.known_secrets()),
            look.policy.clone(),
        );
        let mut consumer = consumer.with_run_still_current(self.is_current());
        if let Some(bubble) = bubble {
            consumer = consumer.with_on_new_message(bubble.closer());
        }
        Some(Growing {
            handle,
            task: tokio::spawn(consumer.run()),
            takes_parts,
        })
    }

    /// Gives the message to the model and shows what the turn does until it ends.
    async fn run_in(
        &self,
        look: &Look,
        chat: &Chat,
        message: NewMessage,
        growing: Option<&Growing>,
        bubble: Option<Bubble>,
        traces: &Traces,
    ) -> Result<EndOfTurn, TurnError> {
        let (gateway, session) = (&self.all.gateway, &chat.session);
        let outbox = match growing {
            Some(growing) if growing.takes_parts => Outbox::default(),
            _ => Outbox::of_whole_answers(),
        };
        session.watch(&outbox).await.map_err(TurnError::Refused)?;
        let submission = message.submission_id.clone();
        let submitted = session.submit(&outbox, message).await;
        if let Err(problem) = submitted {
            session.forget(&outbox);
            return Err(TurnError::Refused(problem));
        }
        let (errands, tasks) = mpsc::unbounded_channel();
        let errands_done = tokio::spawn(run_errands(tasks));
        let mut show = Show {
            turn: self,
            session,
            outbox: &outbox,
            growing,
            errands,
            bubble,
            display: &look.display,
            hide: self.hide(look),
            shows_warnings: look.display.shows_warnings(),
            keeps_phone_numbers: look.display.keeps_phone_numbers(),
            is_stopped: false,
        };
        if let Some(notice) = chat.missing.as_ref().and_then(|gone| gone.notice.as_ref()) {
            show.status(&json!({"kind": "fallback", "text": notice}));
        }
        let heartbeat = self.heartbeat(look, traces);
        let mut gave_up = None;
        {
            let mut silence = look.silence();
            let mut watch = interval(BETWEEN_LOOKS);
            watch.set_missed_tick_behavior(MissedTickBehavior::Delay);
            let work = Arc::clone(session).work(Arc::clone(&gateway.llm));
            let mut work = pin!(gateway.turns.spawn(work));
            loop {
                tokio::select! {
                    frames = outbox.take() => show.frames(frames),
                    ended = &mut work => {
                        ended?;
                        break;
                    }
                    _ = watch.tick(), if gave_up.is_none() => {
                        gave_up = self.watch_silence(session, &mut silence, &show);
                    }
                }
            }
        }
        if let Some(frames) = outbox.take().now_or_never() {
            show.frames(frames);
        }
        session.forget(&outbox);
        if self.is_once.load(Relaxed) {
            self.all.talk.has_new_model.store(true, Relaxed);
        }
        drop(heartbeat);
        let Show {
            bubble, errands, ..
        } = show;
        drop(errands);
        errands_done.await?;
        if let Some(bubble) = bubble {
            bubble.finish().await;
        }
        let mut end = session.end_of(&submission).ok_or(TurnError::NoEnd)?;
        if let Some(gave_up) = gave_up.filter(|_| end.is_interrupted) {
            end.response = gave_up.text();
            end.is_failed = true;
            end.is_interrupted = false;
            end.has_run = true;
            end.error = None;
            end.notice = None;
        }
        Ok(end)
    }

    fn heartbeat(&self, look: &Look, traces: &Traces) -> Option<Heartbeat> {
        let display = &look.display;
        let kind = display.heartbeat();
        if self.is_for_bot() || kind == display::Heartbeat::Off {
            return None;
        }
        let pause = look.time(
            "gateway_notify_interval",
            "HERMES_AGENT_NOTIFY_INTERVAL",
            Duration::from_secs(180),
        )?;
        let words = match kind {
            display::Heartbeat::General => Words::General,
            _ if display.is_on(Switch::ShowsBusyDetail) => Words::Full,
            _ => Words::Short,
        };
        Some(Heartbeat::start(
            Arc::clone(self.channel),
            lanes::as_notice(self.place(), &self.event.source).interim(),
            pause,
            words,
            (Arc::clone(&self.all.talk), self.run),
            Arc::clone(traces),
        ))
    }

    /// Warns of a turn that does nothing, and later stops it.
    fn watch_silence(
        &self,
        session: &Session,
        silence: &mut Silence,
        show: &Show<'_>,
    ) -> Option<GaveUp> {
        let limit = silence.limit?;
        let (_, silent) = session.running_for()?;
        if silent >= limit {
            let gave_up = GaveUp {
                limit,
                silent,
                tool: self.all.talk.doing().and_then(|doing| doing.tool),
                work: session.work_so_far()?,
            };
            gave_up.log(&self.all.place.route);
            session.give_up_turn(None);
            return Some(gave_up);
        }
        let warning = silence
            .warning
            .filter(|warning| silent >= *warning && !silence.is_warned)?;
        silence.is_warned = true;
        if self.is_for_bot() || !show.shows_warnings {
            return None;
        }
        let text = format!(
            "⚠️ I seem to be stuck (no activity for {} min). If nothing happens in the next {} min I'll give up on this task. You can keep waiting, send /stop to cancel it, or /new to start a fresh conversation.",
            minutes(warning),
            minutes(limit.saturating_sub(warning)),
        );
        let (channel, to) = (Arc::clone(self.channel), self.place().interim());
        show.send(async move {
            if let Err(problem) = channel.send(&to, &text).await {
                debug!(target: RUN, "Inactivity warning send error: {}", problem.text);
            }
        });
        None
    }

    fn bubble(&self, look: &Look, traces: &Traces) -> Option<Bubble> {
        // Hermes writes no log of the tools for a webhook either, and no list of them can grow there.
        if !self.is_for_people() {
            return None;
        }
        let mode = look.now.variable("HERMES_TOOL_PROGRESS_MODE");
        let logs = self.all.gateway.home.path().join("logs");
        let has_card = self.event.source.platform == Platform::Slack
            && !self.is_for_bot()
            && self
                .channel
                .relay()
                .is_some_and(RelayChannel::supports_native_task_cards)
            && look.display.chosen_tool_mode(mode) != Some(ToolMode::Off);
        let to = lanes::of_work(self.event, self.channel, has_card);
        let typing_at = Recipient {
            reply_to: self.to.reply_to.clone(),
            ..to.clone()
        };
        let card = has_card.then(|| {
            let (talk, run) = (Arc::clone(&self.all.talk), self.run);
            Box::new(move || talk.stopped_by(run).is_some()) as IsStopped
        });
        Bubble::start(
            Arc::clone(self.channel),
            &look.display,
            mode,
            &logs,
            self.is_for_bot(),
            card,
            Way {
                to,
                typing_at: self.channel.typing_place(typing_at),
                hide: self.hide(look),
                is_current: Box::new(self.is_current()),
                traces: Arc::clone(traces),
            },
        )
    }

    fn hide(&self, look: &Look) -> Hide {
        let agent = &self.all.gateway.agent;
        let redactor = Arc::clone(agent.redactor());
        let known = Arc::clone(agent.known_secrets());
        let keeps_phone_numbers = look.display.keeps_phone_numbers();
        Arc::new(move |text: &str| {
            let hider = Hider {
                redactor: &redactor,
                known: &known,
                keeps_phone_numbers,
                keeps_all: false,
            };
            hider.hide(text)
        })
    }

    async fn new_message(
        &self,
        look: &Look,
        attached: &str,
        chat: &Chat,
        raw_messages: Option<&[StoredMessage]>,
    ) -> NewMessage {
        let profile = &look.now.profile;
        let clips = message::voice_clips(self.event);
        let voices = voices::note(clips, profile.hears_voices).await;
        let mut whole = message::for_model(self.event, profile, attached, voices);
        let mut saved = message::for_history(self.event, &whole);
        if let Some(clock) = &look.clock
            && !whole.is_empty()
            && !message::is_carried_over(self.event)
        {
            let stamped = clock.stamp(&whole, Some(self.event.timestamp.into()));
            saved.get_or_insert(mem::replace(&mut whole, stamped));
        }
        let noted = {
            let note = self.all.talk.note.lock();
            let mut note = note.unwrap_or_else(PoisonError::into_inner);
            // The chat keeps the note about the model of this turn, so the next turn says that it is over.
            let next = self.is_once.load(Relaxed).then(|| END_OF_ONCE.to_owned());
            mem::replace(&mut *note, next)
        };
        if let Some(note) = noted {
            let noted = format!("{note}\n\n{whole}");
            saved.get_or_insert(mem::replace(&mut whole, noted));
        }

        let window = resume::auto_continue_freshness_window(&look.yaml, |name| {
            look.now.variable(name).map(str::to_owned)
        });
        let interrupted = Interruption {
            entry: &chat.entry,
            last: raw_messages,
            unanswered_in: raw_messages,
            separates_overheard: self
                .event
                .channel_prompt
                .as_deref()
                .is_some_and(|prompt| prompt.contains(OVERHEARD)),
            window,
            is_interactive: self.is_for_people(),
        };
        let ends_with_result =
            raw_messages.is_some_and(|messages| resume::last_message_info(messages).1);
        if let Some((for_model, for_history)) = interrupted.note(&whole) {
            let had_text = !whole.trim().is_empty();
            whole = for_model;
            match for_history {
                Some(text) if had_text => {
                    saved.get_or_insert(text);
                }
                Some(text) => saved = Some(text),
                None => {}
            }
        } else if !interrupted.is_marked() && ends_with_result && interrupted.is_recent() {
            let wrapped = resume::wrap_fresh_tool_tail(&whole);
            saved.get_or_insert(mem::replace(&mut whole, wrapped));
        }
        let wire = |text: &str| WireText::from(Wtf8::new(text));
        NewMessage {
            submission_id: SubmissionId::from(random_hex()),
            text: wire(saved.as_deref().unwrap_or(&whole)),
            text_for_model: saved.is_some().then(|| wire(&whole)),
            options: MessageOptions {
                is_finite: None,
                is_unattended: false,
                is_from_hermes: false,
                takes_many_questions: false,
                surface: None,
                admission: self.admission.clone(),
            },
        }
    }

    async fn finish_growing(&self, mut growing: Growing, end: &EndOfTurn) -> Option<Shown> {
        let is_whole = !end.is_failed
            && !end.is_interrupted
            && !end.is_partial
            && end.has_run
            && !end.response.trim().is_empty()
            && end.response.trim() != "(empty)";
        // The last edit clears the line that says that the bot types.
        self.typing.pause(true);
        growing
            .handle
            .finish(is_whole.then(|| end.response.clone()));
        match timeout(TIME_TO_FINISH, &mut growing.task).await {
            Ok(Ok(outcome)) => Some(Shown {
                outcome,
                took_parts: growing.takes_parts,
            }),
            Ok(Err(problem)) => {
                warn!(target: RUN, "The stream of the answer ended early: {problem}");
                None
            }
            Err(_) => {
                growing.handle.cancel();
                growing.task.await.ok().map(|outcome| Shown {
                    outcome,
                    took_parts: growing.takes_parts,
                })
            }
        }
    }

    /// Whether an answer of only a marker for silence sends nothing. In a shared chat it does so too when nobody wants
    /// warnings, because the answer would be one.
    fn may_be_silent(look: &Look, event: &MessageEvent) -> MayBeSilent {
        let source = &event.source;
        let room = Room::of(&look.now.choices.settings, source);
        if event.reply_expected == Some(false) {
            return MayBeSilent::Yes;
        }
        match room.may_be_silent {
            Some(true) => MayBeSilent::Yes,
            None if source.chat_kind != ChatKind::Direct && !look.display.shows_warnings() => {
                MayBeSilent::InPlaceOfAWarning
            }
            _ => MayBeSilent::No,
        }
    }

    /// The same messages that came again before the answer. Without a waiter, the first of them has its place.
    fn copies(&self) -> impl Iterator<Item = Waiter> {
        let waiting = &self.all.talk.waiting;
        let copies = self.request.map(|request| waiting.take_copies(request));
        let others = usize::from(self.waiter.is_none());
        copies.unwrap_or_default().into_iter().skip(others)
    }

    fn delivery<'d>(
        &'d self,
        look: &'d Look,
        channel: &'d Arc<Connection>,
        event: &'d MessageEvent,
        turn_token: Option<String>,
    ) -> Delivery<'d> {
        let Turns {
            gateway,
            bot,
            place,
            ..
        } = self.all;
        Delivery {
            channel,
            to: recipient(event),
            policy: &look.policy,
            gateway,
            place,
            shows_warnings: look.display.shows_warnings(),
            pause: look.pause,
            ledger: Some(LedgerBracket {
                gateway,
                bot,
                yaml: &look.yaml,
                route: &place.route,
                scope: &place.scope,
                event,
                is_ephemeral: false,
                turn_token,
            }),
        }
    }

    /// What the answer quotes, and the message under which the ledger keeps it.
    ///
    /// The last answer of a row of turns quotes the message that opened the first of them, see [`Turns::opened`]. The
    /// answers before it go another way (`_deliver_queued_first_response`).
    fn place_of_the_answer(&self, end: &EndOfTurn) -> (Recipient, MessageEvent) {
        let talk = &self.all.talk;
        if let Some(own) = talk.before_another(self.run, self.event, end.unheard.is_some()) {
            let to = recipient(&own);
            return (
                to,
                MessageEvent {
                    text: String::new(),
                    ..own
                },
            );
        }
        let opener = self.all.opened(self.run, self.event, self.opener);
        let to = recipient(&opener);
        let answered = self.answered();
        let mut recorded = opener;
        if !answered.message_id.is_empty() {
            recorded.message_id.clone_from(&answered.message_id);
        }
        (to, recorded)
    }

    /// Sends the answer, or what is still missing of it. Returns whether there was one.
    async fn deliver(
        &self,
        chat: &Chat,
        look: &Look,
        end: &EndOfTurn,
        shown: Option<&Shown>,
        took: Duration,
        turn_token: &mut Option<String>,
    ) -> (ProcessingOutcome, bool) {
        self.end_work(end).await;
        let talk = &self.all.talk;
        let route = &self.all.place.route;
        if talk.is_overtaken(self.run) {
            info!(target: BASE, "[{}] Suppressing stale response for interrupted session {route}", self.channel.log_name());
            return (ProcessingOutcome::Cancelled, false);
        }
        let answered = self.answered();
        let (to, recorded) = self.place_of_the_answer(end);
        let to = &to;
        let hider = self.hider(look.display.keeps_phone_numbers());
        let reader = Reader {
            is_bot: self.is_for_bot(),
            may_be_silent: Self::may_be_silent(look, &answered),
            shows_reasoning: look.display.is_on(Switch::ShowsReasoning),
        };
        let place = &self.event.source.chat_id;
        let reply = wording::reply(end, reader, &hider, &look.display, place);
        if reply.is_silent {
            return (ProcessingOutcome::Success, false);
        }
        let is_model_text = !end.is_failed && is_answer(&end.response);
        let mut channel = self.all.bot.channel();
        let channel = channel.get_or_insert_with(|| Arc::clone(self.channel));
        let has_footer = !end.is_failed && !reply.text.is_empty() && !self.is_for_bot();
        let footer = if has_footer {
            hider.hide(&footer(chat, look, end, took))
        } else {
            String::new()
        };
        // The answer to a text that came too late for the turn is the one that the copies wait for.
        let goes_to_copies = end.unheard.is_none();
        if self.is_cut() {
            if goes_to_copies && shown.is_none() {
                self.answer_copies(look, channel, &reply.text, &footer, is_model_text)
                    .await;
            }
            return (outcome_without_an_answer(end), !reply.text.is_empty());
        }
        let mut is_shown = false;
        if let Some(shown) = shown.filter(|_| is_model_text) {
            let check = reconcile::Check {
                channel,
                to,
                route,
                is_current: &self.is_current(),
                took_parts: shown.took_parts,
            };
            is_shown = check
                .has_arrived(&shown.outcome, &end.response, &reply.text)
                .await;
            if !talk.is_current(self.run) {
                return (ProcessingOutcome::Cancelled, false);
            }
        }
        let mut delivery = self.delivery(look, channel, &recorded, turn_token.take());
        delivery.to = to.clone();
        let delivery_uncertain =
            is_shown && is_model_text && shown.is_some_and(|s| s.outcome.delivery_uncertain);
        self.typing.pause(true);
        let send = delivery.send(
            &reply.text,
            &footer,
            is_shown,
            !is_model_text,
            delivery_uncertain,
        );
        let outcome = tokio::select! {
            biased;
            () = cut(self.waiter) => outcome_without_an_answer(end),
            delivered = send => outcome_of(delivered, &reply.text),
        };
        if let Some(remaining) = delivery.ledger.and_then(|ctx| ctx.turn_token) {
            *turn_token = Some(remaining);
        }
        // An answer that grew in the chat is there for all of them.
        if goes_to_copies && !is_shown {
            self.answer_copies(look, channel, &reply.text, &footer, is_model_text)
                .await;
        }
        let is_answered = is_shown || !reply.text.is_empty();
        (outcome, is_answered)
    }

    async fn answer_copies(
        &self,
        look: &Look,
        channel: &Arc<Connection>,
        text: &str,
        footer: &str,
        is_model_text: bool,
    ) {
        for copy in self.copies() {
            let mut delivery = self.delivery(look, channel, &copy.event, None);
            let send = delivery.send(text, footer, false, !is_model_text, false);
            tokio::select! {
                biased;
                () = cut(Some(&copy)) => {}
                _ = send => {}
            }
        }
    }

    /// What the turn leaves behind for the next one.
    fn settle(&self, look: &Look, end: &EndOfTurn, is_answered: bool) {
        let source = &self.event.source;
        let (guard, settings) = (&self.all.bot.access.bot_loops, &look.now.choices.bot_loops);
        if source.is_bot
            && is_answered
            && let Some(bot) = &source.user_id
        {
            guard.note_reply(settings, &source.chat_id, bot);
        }
        guard.settle(settings, &source.chat_id, &end_for_bots(end));
    }

    /// Notes the turn in the saved route. This comes before the conversation is free, because a command can change
    /// the same route.
    async fn note(&self, chat: &Chat, end: &EndOfTurn, is_first: bool) {
        let (gateway, place) = (&self.all.gateway, &self.all.place);
        if !self.all.talk.is_current(self.run) {
            return;
        }
        let next = self
            .all
            .talk
            .before_another(self.run, self.event, end.unheard.is_some());
        let is_kept = end.failure_reason != Some("content_policy_blocked")
            && !wording::is_context_overflow(end);
        if chat.session.leaves_note(is_first, next.is_some())
            && is_kept
            && let Some(id) = saved_id(chat)
        {
            chats::mark_first_turn(gateway, id).await;
        }
        if resume::should_clear_resume_pending(end) {
            let key = place.route.clone();
            let scope = place.scope.clone();
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            if let Err(problem) = gateway
                .storage
                .write(move |store| store.clear_resume_pending(&key, &scope, now))
                .await
            {
                debug!(target: RUN, "clear_resume_pending failed for {}: {problem}", place.route);
            }
            resume::clear_restart_failure_count(gateway.home.path(), &place.route);
        }
        chats::note_turn(gateway, place, end.context_tokens).await;
        if end.is_exhausted {
            let source = &self.event.source;
            let moved = chats::reset_exhausted(gateway, place, source, &chat.session).await;
            self.all.talk.go_on_in_a_new_chat(moved > 0);
        }
    }
}

fn saved_id(chat: &Chat) -> Option<SavedId> {
    SavedId::new(chat.entry["session_id"].as_str()?).ok()
}

fn is_answer(response: &str) -> bool {
    let text = response.trim();
    !text.is_empty() && text != "(empty)" && !is_intentional_silence_response(response)
}

const fn outcome_of(delivered: Delivered, text: &str) -> ProcessingOutcome {
    let is_fine = if delivered.was_tried {
        delivered.has_arrived
    } else {
        text.is_empty()
    };
    if is_fine {
        ProcessingOutcome::Success
    } else {
        ProcessingOutcome::Failure
    }
}

/// The line below the answer. The name of a model or a folder in it can hold a key.
fn footer(chat: &Chat, look: &Look, end: &EndOfTurn, took: Duration) -> String {
    let user_home = env::home_dir();
    wording::footer(
        &FooterFacts {
            model: end.model.as_deref(),
            served_model: end.served_model.as_deref(),
            context_tokens: end.context_tokens,
            context_length: end.context_length,
            folder: chat.session.folder().map(Path::new),
            user_home: user_home.as_deref(),
            turn: took,
        },
        &look.display,
    )
}

/// As `_executed_outcome` in `gateway/session_producer_lifecycle.py`.
const fn outcome_without_an_answer(end: &EndOfTurn) -> ProcessingOutcome {
    if end.is_interrupted {
        ProcessingOutcome::Cancelled
    } else if end.is_failed || end.error.is_some() {
        ProcessingOutcome::Failure
    } else {
        ProcessingOutcome::Success
    }
}

fn end_for_bots(end: &EndOfTurn) -> bot_loops::TurnEnd {
    if !end.is_failed && !end.is_interrupted && !end.is_partial {
        return bot_loops::TurnEnd::Finished;
    }
    let reason = end.failure_reason.filter(|_| !end.can_retry);
    match reason.filter(|reason| ACCOUNT_FAILURES.contains(reason)) {
        None => bot_loops::TurnEnd::Other,
        Some(reason) => bot_loops::TurnEnd::Refused {
            reason,
            resets_in: end.resets_at.map(until),
        },
    }
}

fn until(seconds: f64) -> Duration {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Duration::try_from_secs_f64(seconds)
        .unwrap_or_default()
        .saturating_sub(now)
}

/// A text that grew, and whether it got each word of the model.
struct Shown {
    outcome: StreamOutcome,
    took_parts: bool,
}

fn id_of_call(payload: &Value) -> String {
    payload["tool_id"].as_str().unwrap_or_default().to_owned()
}

type Errand = futures_util::future::BoxFuture<'static, ()>;

/// Sends the notices of a turn in their order. The turn does not wait for them.
async fn run_errands(mut errands: mpsc::UnboundedReceiver<Errand>) {
    while let Some(errand) = errands.recv().await {
        errand.await;
    }
}

/// Shows in the chat what the turn does.
struct Show<'t> {
    turn: &'t OneTurn<'t>,
    session: &'t Arc<Session>,
    outbox: &'t Outbox,
    growing: Option<&'t Growing>,
    errands: mpsc::UnboundedSender<Errand>,
    bubble: Option<Bubble>,
    display: &'t Display,
    hide: Hide,
    shows_warnings: bool,
    keeps_phone_numbers: bool,
    is_stopped: bool,
}

impl Show<'_> {
    fn frames(&mut self, frames: Vec<Frame>) {
        let turns = self.turn.all;
        // A stop can come before the turn runs. Then it had nothing to stop.
        if !self.is_stopped
            && let Some(cause) = turns.talk.stopped_by(self.turn.run)
        {
            self.is_stopped = self.session.stop_turn(cause);
        }
        for frame in frames {
            if !self.outbox.is_current(&frame) {
                continue;
            }
            match serde_json::from_str::<Value>(&frame.text) {
                Ok(frame) => self.frame(&frame),
                Err(problem) => {
                    warn!(target: RUN, "An event of the turn is not readable: {problem}");
                }
            }
        }
    }

    fn frame(&mut self, frame: &Value) {
        let payload = &frame["params"]["payload"];
        let text = payload["text"].as_str();
        let talk = &self.turn.all.talk;
        match frame["params"]["type"].as_str().unwrap_or_default() {
            "message.start" => talk.has_begun(self.turn.run),
            "message.delta" => {
                let Some(growing) = self.growing.filter(|growing| growing.takes_parts) else {
                    return;
                };
                match text {
                    Some(text) => growing.handle.on_delta(text),
                    None => growing.handle.on_segment_break(),
                }
            }
            "message.interim" => self.comment(text.unwrap_or_default(), payload),
            "reasoning.available" => {
                if let Some(bubble) = &self.bubble {
                    bubble.thought(text.unwrap_or_default());
                }
            }
            "status.update" => self.status(payload),
            "tool.start" => {
                let name = payload["name"].as_str().unwrap_or_default();
                talk.uses_tool(self.turn.run, Some(name));
                let preview = payload["context"].as_str().unwrap_or_default();
                self.says_what_it_does(Some((name, preview)));
                if !self.is_stopped
                    && let Some(bubble) = &self.bubble
                {
                    bubble.tool(name, preview, &payload["args"]);
                    bubble.step(|| Step::Started {
                        id: id_of_call(payload),
                        tool: name.to_owned(),
                        preview: preview.to_owned(),
                    });
                }
            }
            "tool.complete" => {
                talk.uses_tool(self.turn.run, None);
                self.says_what_it_does(None);
                if !self.is_stopped
                    && let Some(bubble) = &self.bubble
                {
                    bubble.step(|| Step::Ended {
                        id: id_of_call(payload),
                        tool: payload["name"].as_str().unwrap_or_default().to_owned(),
                        is_error: payload["is_error"] == true,
                    });
                }
            }
            "approval.request" => self.ask(payload),
            "approval.settled" => self.turn.typing.pause(false),
            _ => {}
        }
    }

    /// Puts the running tool into the line "typing…", where the chat app shows a text there (`_progress_live_status`).
    fn says_what_it_does(&self, tool: Option<(&str, &str)>) {
        let turn = self.turn;
        if !turn
            .channel
            .relay()
            .is_some_and(RelayChannel::shows_status_text)
            || self.display.live_status() == LiveStatus::Off
        {
            return;
        }
        let Some((name, preview)) = tool else {
            turn.channel.set_doing(&turn.to.chat_id, None);
            return;
        };
        if turn.all.talk.is_current(turn.run) {
            let phrase = progress::phrase(self.display, name, &(self.hide)(preview));
            turn.channel.set_doing(&turn.to.chat_id, phrase);
        }
    }

    /// What the model says between two tools.
    fn comment(&self, text: &str, payload: &Value) {
        let Some(growing) = self.growing else {
            return;
        };
        if growing.takes_parts && payload["already_streamed"] == true {
            growing.handle.on_segment_break();
        } else {
            growing.handle.on_commentary(text);
        }
    }

    fn status(&self, payload: &Value) {
        let turn = self.turn;
        let kind = payload["kind"].as_str().unwrap_or("lifecycle").to_owned();
        // Each line that a turn of ferrmes shows is a warning (`_emit_diagnostic_status`).
        if turn.is_for_bot() || !self.shows_warnings {
            return;
        }
        let hider = turn.hider(self.keeps_phone_numbers);
        let Some(text) = hider.status(payload["text"].as_str().unwrap_or_default()) else {
            return;
        };
        let (channel, to) = (Arc::clone(turn.channel), turn.place());
        let key = format!("{}:run:{:?}:{kind}", turn.all.place.route, turn.run);
        let is_current = turn.is_current();
        self.send(async move {
            if !is_current() {
                return;
            }
            if let Err(problem) = channel.send_or_update_status(&to, &key, &text).await {
                warn!(target: RUN, "status_callback error: {}", problem.text);
            }
        });
    }

    fn ask(&self, payload: &Value) {
        let turn = self.turn;
        let agent = &turn.all.gateway.agent;
        let state = agent.approvals();
        let route = &turn.all.place.route;
        let id = payload["prompt_id"].as_str().unwrap_or_default();
        let waiting = state.list_gateway_approvals(route);
        let Some(request) = waiting.into_iter().find(|request| request.request_id == id) else {
            return;
        };
        turn.typing.pause(true);
        let asker = Arc::new(Asker {
            channel: Arc::clone(turn.channel),
            to: turn.place(),
            route: route.clone(),
            state: Arc::clone(state),
            known: Arc::clone(agent.known_secrets()),
            is_for_bot: turn.is_for_bot(),
            is_current: Arc::new(turn.is_current()),
        });
        // The text before the question must be in the chat first.
        let shown = self.growing.map(|growing| growing.handle.flush_pending());
        self.send(async move {
            if let Some(shown) = shown {
                timeout(TIME_TO_FINISH, shown).await.ok();
            }
            asker.ask(request).await;
        });
    }

    fn send(&self, errand: impl Future<Output = ()> + Send + 'static) {
        self.errands.send(errand.boxed()).ok();
    }
}
