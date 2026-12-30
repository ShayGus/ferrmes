//! What follows a request to the model that did not work.
//!
//! As in Hermes, there are four kinds of tries, one around the other: a broken connection is opened again two
//! times, this and other problems get `agent.api_max_retries` tries, a problem of the connection gets them once
//! more, and at last come `agent.auto_recovery_cycles` rounds with long pauses. A computer without a network
//! waits until the network is back.
//!
//! The rules and the texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::VecDeque,
    mem,
    time::{Duration, Instant},
};

use chrono::{DateTime, Local, TimeDelta, Utc};

use super::{
    config::Route,
    llm::{LlmError, Reason},
};

const MAX_EMPTY_ANSWERS: u32 = 3;
const MAX_REMINDERS: u32 = 2;
const LONGEST_PAUSE: Duration = Duration::from_mins(10);
const LONGEST_PAUSE_OF_A_ROUND: Duration = Duration::from_mins(2);
/// A person feels a longer pause, so its notice does not wait for the end of the turn.
const LONG_PAUSE: Duration = Duration::from_mins(1);
/// A server without a reason for its error is asked once in this time for the whole answer.
const BETWEEN_WHOLE_ANSWERS: Duration = Duration::from_mins(1);
/// How long the rounds for one outage go on, and how long the chat gets no new rounds after that.
const LONGEST_OUTAGE: TimeDelta = TimeDelta::hours(1);
/// The last request of an outage begins this long before the end.
const MARGIN: TimeDelta = TimeDelta::seconds(1);
/// A server or a proxy can refuse a request of this size without a word.
const LARGE_REQUEST: usize = 256 * 1024;

/// A text for the person while the turn runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    /// Stays in the chat.
    Line(String),
    /// Stands in the line that says what the gateway does now. The next text replaces it.
    Now(String),
    /// A program prints it as it is.
    Print(String),
    /// A part of the answer.
    Text(String),
    /// The model wrote this text as a whole, and the turn goes on after it.
    Whole(String),
}

/// What the gateway does next for the same part of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Sends the request again.
    Ask,
    /// Sends it again, and does not ask for a stream. Some servers give the reason for an error only then.
    AskForTheWholeAnswer,
    /// Waits, and then calls [`Recovery::after_pause`].
    Pause(Duration),
    /// Looks if the server or the proxy takes connections, and then calls [`Recovery::network_is`].
    CheckNetwork,
    /// Calls [`Recovery::network_is`] again. The network is back, and the chat waited for its place in the line.
    GoOnInLine,
    /// Runs the tools that the model called.
    RunTools,
}

/// What a chat knows about its model server. It lives longer than a turn.
#[derive(Default)]
pub(super) struct Health {
    outage: Option<Outage>,
    asked_for_whole_answer: Option<Instant>,
    /// The server has no streams, or only empty ones. Then each request wants the whole answer.
    pub(super) takes_no_stream: bool,
}

/// A time in which the server gave only errors. The rounds of all turns in this time count together.
struct Outage {
    began: DateTime<Local>,
    last_round: DateTime<Local>,
    rounds: u32,
    rounds_left: u32,
    gave_up: Option<GaveUp>,
}

#[derive(Clone, Copy)]
struct GaveUp {
    at: DateTime<Local>,
    was_too_long: bool,
}

impl Outage {
    fn new(rounds: u32, now: DateTime<Local>) -> Self {
        Self {
            began: now,
            last_round: now,
            rounds,
            rounds_left: rounds,
            gave_up: None,
        }
    }

    fn end(&self) -> DateTime<Local> {
        self.began + LONGEST_OUTAGE
    }

    /// Whether the errors of now belong to this outage.
    fn goes_on(&self, now: DateTime<Local>) -> bool {
        now < self.gave_up.map_or(self.last_round, |gave_up| gave_up.at) + LONGEST_OUTAGE
    }

    /// Whether there are no more rounds. Then it says so.
    fn is_given_up(&mut self, now: DateTime<Local>) -> Option<String> {
        if self.gave_up.is_none() && (now >= self.end() || self.rounds_left == 0) {
            self.gave_up = Some(GaveUp {
                at: now,
                was_too_long: now >= self.end(),
            });
        }
        let since = self.began.format("%H:%M");
        Some(if self.gave_up?.was_too_long {
            format!(
                "⏳ Automatic recovery stopped — the provider has been unavailable since {since} and the \
                 {}-minute outage budget ran out.",
                LONGEST_OUTAGE.num_minutes()
            )
        } else {
            format!(
                "⏳ Automatic recovery gave up after {} cycles — the provider is still unavailable (since \
                 {since}).",
                self.rounds
            )
        })
    }
}

impl Health {
    /// The server answered.
    pub(super) fn is_good(&mut self) {
        self.outage = None;
    }

    /// The person stopped the turn. The next one gets new rounds, if the gateway did not give up.
    pub(super) fn was_stopped(&mut self) {
        self.outage.take_if(|outage| outage.gave_up.is_none());
    }

    /// Uses one of the `rounds` of the outage. Returns the outage, or why there is no round.
    fn use_round(&mut self, rounds: u32, now: DateTime<Local>) -> Result<&Outage, String> {
        self.outage.take_if(|outage| !outage.goes_on(now));
        let outage = self.outage.get_or_insert_with(|| Outage::new(rounds, now));
        if let Some(notice) = outage.is_given_up(now) {
            return Err(notice);
        }
        outage.rounds_left -= 1;
        outage.last_round = now;
        Ok(outage)
    }
}

/// The tries for one turn.
pub(super) struct Recovery {
    /// Gives a number from 0 to 1 for a part of each pause.
    chance: fn() -> f64,
    part: Part,
    /// The lines about the tries. A person sees them only if the turn fails.
    trail: Vec<Notice>,
    notices: VecDeque<Notice>,
    /// What a person reads who stops the turn during a pause.
    waits_for: Option<String>,
    empty_answers: Vec<EmptyAnswer>,
    reminders: u32,
}

/// The tries for one part of an answer.
#[derive(Default)]
struct Part {
    reconnections: u32,
    /// The connection broke while the model wrote a call.
    is_in_call: bool,
    /// The number of requests that failed, without the reconnections.
    tries: u32,
    has_new_connection: bool,
    rounds: u32,
    /// The round of now counts for the outage.
    is_round_of_outage: bool,
    /// The problem that led to the question for the whole answer, to a round or to a wait for the network.
    problem: Option<LlmError>,
    network: NetworkWait,
}

#[derive(Default)]
struct NetworkWait {
    waited: Duration,
    /// When the wait of now began, and the number of looks at the network.
    now: Option<(Instant, u32)>,
    /// The network is back, and this chat has its place in the line of all chats that waited.
    is_in_line: bool,
}

/// An answer of the model without text.
#[derive(PartialEq, Eq)]
pub(super) struct EmptyAnswer {
    /// The `finish_reason`.
    pub(super) reason: String,
    pub(super) has_thoughts: bool,
    /// Whether the server says that the model wrote something.
    pub(super) has_tokens: Option<bool>,
}

impl EmptyAnswer {
    /// Whether the model really wrote nothing.
    fn is_proven(&self) -> bool {
        self.has_tokens.map_or(!self.has_thoughts, |has| !has)
    }
}

impl Recovery {
    pub(super) fn new(chance: fn() -> f64) -> Self {
        Self {
            chance,
            part: Part::default(),
            trail: Vec::new(),
            notices: VecDeque::new(),
            waits_for: None,
            empty_answers: Vec::new(),
            reminders: 0,
        }
    }

    pub(super) fn take_notices(&mut self) -> impl Iterator<Item = Notice> + use<> {
        mem::take(&mut self.notices).into_iter()
    }

    /// The text of the pause of now for a person who stops the turn.
    pub(super) fn waits_for(&self) -> Option<&str> {
        self.waits_for.as_deref()
    }

    /// How many requests for this part failed.
    pub(super) fn tries(&self) -> u32 {
        self.part.tries
    }

    /// Whether the next request only opens a broken stream again.
    pub(super) fn is_reconnecting(&self) -> bool {
        self.part.reconnections > 0
    }

    /// The next request is for another part of the answer.
    pub(super) fn start_part(&mut self) {
        self.part = Part::default();
    }

    /// Shows what the gateway tried, because the turn fails.
    pub(super) fn show_trail(&mut self, last: Option<String>) {
        let trail = mem::take(&mut self.trail);
        self.notices.extend(trail);
        self.notices.extend(last.map(Notice::Line));
    }

    /// The person sees the line if the turn fails.
    pub(super) fn say_later(&mut self, line: String) {
        self.trail.push(Notice::Line(line));
    }

    /// Prints the text if the turn fails.
    pub(super) fn print_later(&mut self, text: String) {
        self.trail.push(Notice::Print(text));
    }

    pub(super) fn print(&mut self, text: String) {
        self.notices.push_back(Notice::Print(text));
    }

    /// Adds a text of the gateway to the answer that the person sees.
    pub(super) fn add_text(&mut self, text: String) {
        self.notices.push_back(Notice::Text(text));
    }

    pub(super) fn show_whole(&mut self, text: String) {
        self.notices.push_back(Notice::Whole(text));
    }

    /// The model gave a text, so what the turn tried before for an answer counts no more.
    pub(super) fn end_empty_answers(&mut self) {
        self.reminders = 0;
        self.empty_answers.clear();
        self.trail.clear();
    }

    /// The model ran tools. As in Hermes, its empty answers count on, unless one of them had only thoughts.
    pub(super) fn after_tools(&mut self) {
        if mem::take(&mut self.reminders) > 0 {
            self.empty_answers.clear();
        }
    }

    /// Whether the turn sends the same request again, although the person saw a text beside the call that broke.
    pub(super) fn reconnects_in_call(&mut self, error: &LlmError, route: &Route) -> bool {
        self.part.is_in_call =
            error.name_of_drop().is_some() && self.part.reconnections < route.reconnections;
        self.part.is_in_call
    }

    pub(super) fn show(&mut self, line: String) {
        self.notices.push_back(Notice::Line(line));
    }

    pub(super) fn say_now(&mut self, text: String) {
        self.notices.push_back(Notice::Now(text));
    }

    fn pause(&mut self, pause: Duration, waits_for: Option<String>) -> Step {
        self.waits_for = waits_for;
        Step::Pause(pause)
    }

    /// The pause before the next try: `seconds`, two times as long for each try, and up to `share` of it more, so
    /// that many chats do not ask at the same moment.
    fn with_jitter(&self, number: u32, seconds: u64, longest: Duration, share: f64) -> Duration {
        let doubled = 2_u32.saturating_pow(number.saturating_sub(1));
        let pause = Duration::from_secs(seconds)
            .saturating_mul(doubled)
            .min(longest);
        pause + pause.mul_f64(share * (self.chance)())
    }

    /// Decides what follows a request that failed. An error ends the turn.
    pub(super) fn after_error(
        &mut self,
        error: LlmError,
        sent: &Sent<'_>,
        health: &mut Health,
        now: Instant,
    ) -> Result<Step, LlmError> {
        if let Some(name) = error.name_of_drop() {
            let all = sent.route.reconnections.saturating_add(1);
            if self.part.reconnections < sent.route.reconnections {
                self.part.reconnections += 1;
                let number = self.part.reconnections;
                let kind = if mem::take(&mut self.part.is_in_call) {
                    "drop mid tool-call"
                } else {
                    "drop"
                };
                tracing::warn!(
                    target: "agent.stream_diag",
                    parent: None,
                    "Stream {kind} on attempt {number}/{all} — retrying. provider={} error_type={name} \
                     error={error}",
                    sent.route.provider
                );
                self.say_later(format!(
                    "⚠️ {} stream {kind} ({name}) after {:.1}s — attempt {number}/{all} dropped, reconnecting",
                    sent.route.provider,
                    now.duration_since(sent.at).as_secs_f64()
                ));
                return Ok(self.pause(Duration::from_secs(1 << (number - 1).min(2)), None));
            }
            tracing::warn!(
                target: "agent.stream_diag",
                parent: None,
                "Stream exhausted on attempt {all}/{all} — retrying. provider={} error_type={name} error={error}",
                sent.route.provider
            );
            let notice = if matches!(error, LlmError::Empty) {
                format!(
                    "❌ Provider returned an empty response stream after {all} attempts. The provider may be \
                     experiencing issues — try again in a moment."
                )
            } else {
                no_stream(sent, all)
            };
            // Hermes says it once for a connection that breaks, and each time for an empty answer.
            let notice = Notice::Line(notice);
            if matches!(error, LlmError::Empty) || !self.trail.contains(&notice) {
                self.trail.push(notice);
            }
        }
        if matches!(error, LlmError::EmptyFrame) {
            health.takes_no_stream = true;
            tracing::warn!(
                target: "agent.chat_completion_helpers",
                parent: None,
                "Provider stream returned an empty SSE frame (keepalive, no payload) before any delta — switching \
                 {}/{} to non-streaming on this route.",
                sent.route.provider,
                sent.route.model
            );
            self.notices.push_back(Notice::Line(
                "⚠️ Provider stream returned an empty keepalive frame — retrying this turn without streaming \
                 (streaming stays off on this route)."
                    .to_owned(),
            ));
        }
        health.takes_no_stream |= error.rejects_streams();
        let is_time_for_whole_answer = health
            .asked_for_whole_answer
            .is_none_or(|then| now.duration_since(then) >= BETWEEN_WHOLE_ANSWERS);
        if error.is_server_error() && is_time_for_whole_answer {
            health.asked_for_whole_answer = Some(now);
            self.part.problem = Some(error);
            return Ok(Step::AskForTheWholeAnswer);
        }
        self.try_again(error, sent.route, health)
    }

    /// The question for the whole answer failed too. Its reason counts only if it is about the request.
    pub(super) fn after_error_of_whole_answer(
        &mut self,
        error: LlmError,
        route: &Route,
        health: &mut Health,
    ) -> Result<Step, LlmError> {
        let first = self.part.problem.take();
        let counts = error.status().is_some_and(|status| status.as_u16() < 500);
        let error = first.filter(|_| !counts).unwrap_or(error);
        self.try_again(error, route, health)
    }

    fn try_again(
        &mut self,
        error: LlmError,
        route: &Route,
        health: &mut Health,
    ) -> Result<Step, LlmError> {
        self.say_now(String::new());
        self.part.reconnections = 0;
        self.part.tries += 1;
        let (tries, all) = (self.part.tries, route.attempts.get());
        let Route {
            provider, model, ..
        } = route;
        let can_retry = error.reason().can_retry();
        tracing::warn!(
            target: "agent.conversation_loop",
            "API call failed (attempt {tries}/{all}{}) error_type={} provider={provider} model={model} \
             summary={}",
            if can_retry || error.reason().is_size() { "" } else { ", not retryable" },
            error.reason().name(),
            error.log_message(),
        );
        if !can_retry {
            return Err(error);
        }
        if tries >= all {
            if error.is_of_connection() && !self.part.has_new_connection {
                self.part.has_new_connection = true;
                self.part.tries = 0;
                let pause = Duration::from_secs(u64::from((3 + tries).min(8)));
                return Ok(self.pause(pause, None));
            }
            let can_be_offline =
                error.has_no_connection() && route.network_wait > self.part.network.waited;
            self.part.problem = Some(error);
            if can_be_offline {
                return Ok(Step::CheckNetwork);
            }
            return self.start_round(route, health);
        }
        let asked_for = error.limit().pause;
        let pause = asked_for.map_or_else(
            || self.with_jitter(tries, 2, LONG_PAUSE, 0.5),
            |pause| pause.min(LONGEST_PAUSE),
        );
        let seconds = pause.as_secs_f64();
        tracing::warn!(
            target: "agent.conversation_loop",
            "Retrying API call in {seconds}s (attempt {tries}/{all}) provider={provider} model={model} \
             error={}",
            error.log_message(),
        );
        let end = error.limit().end;
        let end = end.filter(|_| error.reason() == Reason::RateLimit);
        let reset = end.and_then(until_reset);
        let line = if error.reason() == Reason::RateLimit {
            let reset = reset.as_ref().map(|reset| format!(" Resets in {reset}."));
            format!(
                "⏱️ Rate limited.{} Waiting {seconds:.1}s (attempt {}/{all})...",
                reset.unwrap_or_default(),
                tries + 1
            )
        } else {
            format!("⏳ Retrying in {seconds:.1}s (attempt {tries}/{all})...")
        };
        if error.reason() != Reason::RateLimit && asked_for.is_some_and(|pause| pause > LONG_PAUSE)
        {
            self.notices.push_back(Notice::Line(line));
        } else {
            self.say_later(line);
        }
        let why = reset.map_or_else(
            || "waiting on provider —".to_owned(),
            |reset| format!("rate limited — resets in {reset},"),
        );
        self.say_now(format!(
            "⏳ {why} retrying in {seconds:.0}s (attempt {tries}/{all})"
        ));
        let waits_for = format!("retrying API call after error (retry {tries}/{all})");
        Ok(self.pause(pause, Some(waits_for)))
    }

    /// Starts a round after a longer pause, if the problem can pass and a round is left.
    fn start_round(&mut self, route: &Route, health: &mut Health) -> Result<Step, LlmError> {
        let Some(error) = self.part.problem.take() else {
            return Ok(Step::Ask);
        };
        let rounds = route.recovery_rounds;
        if rounds == 0 || !error.reason().is_temporary() {
            return Err(error);
        }
        let clock = Local::now();
        // A problem of the connection can be one of this computer, so it does not count for the server.
        let counts = error.status().is_some() || error.is_timeout();
        if self.part.rounds >= rounds {
            let outage = health
                .outage
                .as_mut()
                .filter(|outage| outage.gave_up.is_none());
            let notice = outage.and_then(|outage| outage.is_given_up(clock));
            self.notices.push_back(Notice::Line(notice.unwrap_or_else(|| {
                format!(
                    "⏳ Automatic recovery gave up after {rounds} cycles — the provider is still unavailable."
                )
            })));
            return Err(error);
        }
        let (number, all, longest) = if counts {
            match health.use_round(rounds, clock) {
                Ok(outage) => {
                    let left = outage.end() - clock - MARGIN;
                    let number = outage.rounds - outage.rounds_left;
                    (number, outage.rounds, left.to_std().unwrap_or_default())
                }
                Err(notice) => {
                    self.notices.push_back(Notice::Line(notice));
                    return Err(error);
                }
            }
        } else {
            (self.part.rounds + 1, rounds, Duration::MAX)
        };
        self.part.rounds += 1;
        self.part.is_round_of_outage = counts;
        let pause = error.limit().pause.map_or_else(
            || self.with_jitter(number, 15, LONG_PAUSE, 0.2),
            |pause| pause.min(LONGEST_PAUSE_OF_A_ROUND),
        );
        let pause = pause.min(longest);
        tracing::warn!(
            target: "agent.conversation_loop",
            "Provider unavailable ({}) — auto-recovery cycle {number}/{all}, retrying in {:.0}s provider={} \
             model={}",
            error.reason().name(),
            pause.as_secs_f64(),
            route.provider,
            route.model
        );
        let notice = format!(
            "⏳ Provider temporarily unavailable — retrying automatically in {:.0}s (cycle {number}/{all}); \
             press Esc to stop",
            pause.as_secs_f64()
        );
        self.notices.push_back(Notice::Line(notice.clone()));
        self.say_now(notice);
        self.part.problem = Some(error);
        let waits_for = format!("waiting for the provider to recover (cycle {number}/{all})");
        Ok(self.pause(pause, Some(waits_for)))
    }

    /// A pause is over.
    pub(super) fn after_pause(&mut self, health: &mut Health) -> Result<Step, LlmError> {
        self.waits_for = None;
        if self.part.network.now.is_some() {
            return Ok(if self.part.network.is_in_line {
                Step::GoOnInLine
            } else {
                Step::CheckNetwork
            });
        }
        if let Some(error) = self.part.problem.take() {
            // The computer can sleep during the pause, and then the outage is over its limit.
            let now = Local::now();
            let counts = mem::take(&mut self.part.is_round_of_outage);
            let outage = health.outage.as_mut();
            let over = outage.filter(|outage| counts && now >= outage.end());
            if let Some(notice) = over.and_then(|outage| outage.is_given_up(now)) {
                self.notices.push_back(Notice::Line(notice));
                return Err(error);
            }
            self.part.tries = 0;
        }
        Ok(Step::Ask)
    }

    /// Decides what follows a look at the network: does the server or the proxy at `address` take connections?
    /// `place` gives the chat its place in the line, as the time that it waits there.
    pub(super) fn network_is(
        &mut self,
        is_reachable: bool,
        address: &str,
        place: impl FnOnce() -> Duration,
        route: &Route,
        health: &mut Health,
        now: Instant,
    ) -> Result<Step, LlmError> {
        let wait = &mut self.part.network;
        let is_first_look = wait.now.is_none();
        let (began, looks) = wait.now.take().unwrap_or((now, 0));
        let waited = now.duration_since(began);
        let left = route.network_wait.saturating_sub(wait.waited + waited);
        let minutes = route.network_wait.as_secs_f64() / 60.0;
        let waits_for = "waiting for the network to come back".to_owned();
        match is_reachable {
            // The network is good, so the server has the problem.
            true if is_first_look => self.start_round(route, health),
            true => {
                if !mem::replace(&mut wait.is_in_line, true) {
                    let place = place();
                    if !place.is_zero() && place < left {
                        wait.now = Some((began, looks));
                        return Ok(self.pause(place, Some(waits_for)));
                    }
                }
                wait.is_in_line = false;
                tracing::warn!(
                    target: "agent.conversation_loop",
                    "Network back ({address}) after {:.0}s — resuming the API call",
                    waited.as_secs_f64()
                );
                wait.waited += waited;
                self.part.problem = None;
                self.part.tries = 0;
                self.notices.push_back(Notice::Line(format!(
                    "🌐 Network back after {:.0}s — continuing.",
                    waited.as_secs_f64()
                )));
                Ok(Step::Ask)
            }
            false if left.is_zero() => {
                wait.waited = route.network_wait;
                self.notices.push_back(Notice::Line(format!(
                    "🌐 Network wait limit reached after {minutes:.0} min — giving up the wait."
                )));
                self.start_round(route, health)
            }
            false => {
                wait.now = Some((began, looks + 1));
                if is_first_look {
                    tracing::warn!(
                        target: "agent.conversation_loop",
                        "Network unreachable ({address}) — waiting for connectivity, budget {:.0}s left \
                         provider={} model={}",
                        left.as_secs_f64(),
                        route.provider,
                        route.model
                    );
                    let notice = format!(
                        "🌐 Waiting for network — can't reach {address}. The turn continues by itself when it's \
                         back (up to {minutes:.0} min); press Esc to stop"
                    );
                    self.notices.push_back(Notice::Line(notice.clone()));
                    self.say_now(notice);
                }
                let pause = self
                    .with_jitter(looks + 1, 4, Duration::from_secs(12), 0.5)
                    .min(left);
                Ok(self.pause(pause, Some(waits_for)))
            }
        }
    }

    /// Decides what follows an answer without text. The second value says whether the model gets a reminder.
    /// `None` ends the turn.
    pub(super) fn after_empty_answer(
        &mut self,
        answer: EmptyAnswer,
        route: &Route,
    ) -> Option<(Step, bool)> {
        if answer.has_thoughts && self.reminders < MAX_REMINDERS {
            self.reminders += 1;
            tracing::info!(
                target: "agent.conversation_loop",
                "Thinking-only response (no visible content) — requesting completion ({}/{MAX_REMINDERS})",
                self.reminders
            );
            self.say_later(format!(
                "↻ Thinking-only response — requesting completion ({}/{MAX_REMINDERS})",
                self.reminders
            ));
            return Some((Step::Ask, true));
        }
        let has_thoughts = answer.has_thoughts;
        self.empty_answers.push(answer);
        let answers = &self.empty_answers;
        let number = u32::try_from(answers.len()).unwrap_or(u32::MAX);
        let is_same = |answer: &EmptyAnswer| {
            answer.is_proven()
                && answer.reason == answers[0].reason
                && answer.has_tokens == answers[0].has_tokens
        };
        let is_always_empty =
            route.guards_empty_answers && number > 1 && answers.iter().all(is_same);
        if number <= MAX_EMPTY_ANSWERS && !is_always_empty {
            let pause = self.with_jitter(number, 5, LONG_PAUSE, 0.5);
            tracing::warn!(
                target: "agent.conversation_loop",
                "Empty response ({}) — retry {number}/{MAX_EMPTY_ANSWERS} in {:.1}s",
                if has_thoughts {
                    "reasoning but no visible content"
                } else {
                    "no content or reasoning"
                },
                pause.as_secs_f64()
            );
            self.say_later(format!(
                "⚠️ Empty response from model — retrying ({number}/{MAX_EMPTY_ANSWERS}) in {:.0}s",
                pause.as_secs_f64()
            ));
            let waits_for =
                format!("retrying empty response from model (retry {number}/{MAX_EMPTY_ANSWERS})");
            return Some((self.pause(pause, Some(waits_for)), false));
        }
        if is_always_empty {
            tracing::warn!(
                target: "agent.conversation_loop",
                "Repeated empty response detected (finish_reason={}) — skipping remaining retries",
                answers[0].reason
            );
            self.say_later(
                "⚠️ Model is repeatedly returning empty content — skipping further retries to avoid repeat \
                 charges"
                    .to_owned(),
            );
        }
        let retries = number - 1;
        if has_thoughts {
            tracing::warn!(
                target: "agent.conversation_loop",
                "Reasoning-only response after {retries} retries; keeping it out of the terminal result"
            );
        } else {
            tracing::warn!(
                target: "agent.conversation_loop",
                "Empty response (no content or reasoning) after {retries} retries. No fallback available."
            );
        }
        let last = if has_thoughts {
            "⚠️ Model produced reasoning but no visible response after all retries. Returning empty."
        } else {
            "❌ Model returned no content after all retries. No fallback providers configured."
        };
        self.show_trail(Some(last.to_owned()));
        None
    }
}

/// A request that failed.
pub(super) struct Sent<'a> {
    pub(super) route: &'a Route,
    pub(super) at: Instant,
    /// The size of its body.
    pub(super) size: usize,
}

fn no_stream(sent: &Sent<'_>, attempts: u32) -> String {
    let host = sent.route.url.host_str().unwrap_or("the endpoint");
    let kilobytes = (sent.size + 512) / 1024;
    let why = if sent.size >= LARGE_REQUEST {
        "the endpoint or a proxy in front of it may reject requests this large."
    } else {
        "the endpoint looks unreachable — try again in a moment."
    };
    let plural = if attempts == 1 { "" } else { "s" };
    format!(
        "❌ Could not open a stream to {host} after {attempts} attempt{plural} (request {} KB); {why}",
        kilobytes.max(1)
    )
}

/// How long a limit of the server goes on, in the short form of Hermes.
pub(super) fn until_reset(end: DateTime<Utc>) -> Option<String> {
    let seconds = (end - Utc::now()).as_seconds_f64();
    let minutes = seconds / 60.0;
    let hours = minutes / 60.0;
    Some(match seconds {
        ..1.0 => return None,
        ..60.0 => format!("~{seconds:.0}s"),
        ..3600.0 => format!("~{minutes:.0}m"),
        ..86400.0 => match minutes % 60.0 {
            ..1.0 => format!("~{:.0}h", hours.floor()),
            minutes => format!("~{:.0}h {:.0}m", hours.floor(), minutes.floor()),
        },
        _ => format!("~{:.1}d", hours / 24.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `test_sse_connection_lost_retried_as_transient` in `tests/agent/test_streaming.py` of Hermes.
    #[test]
    fn a_lost_connection_in_the_stream_is_opened_again_two_times() {
        let (mut recovery, mut health) = (Recovery::new(|| 0.0), Health::default());
        let now = Instant::now();
        let sent = Sent {
            route: &Route::example(),
            at: now,
            size: 0,
        };
        let mut requests = 0;
        // Then the problem comes to the tries for all problems.
        while recovery.tries() == 0 {
            requests += 1;
            let lost = LlmError::Reported("Network connection lost.".to_owned());
            let next = recovery.after_error(lost, &sent, &mut health, now);
            assert!(matches!(next, Ok(Step::Pause(_))), "{next:?}");
        }
        assert_eq!(requests, 3);
    }

    /// `_await_hop` in Hermes: the time in the line counts for the wait, and is never longer than its rest.
    #[test]
    fn a_chat_stands_in_line_when_the_network_is_back() {
        let route = Route {
            network_wait: Duration::from_secs(20),
            ..Route::example()
        };
        for (place, stands, seconds) in [(0, false, 10), (2, true, 12), (15, false, 10)] {
            let (mut recovery, mut health) = (Recovery::new(|| 0.0), Health::default());
            let start = Instant::now();
            let mut look = |recovery: &mut Recovery, is_reachable, after| {
                let place = || Duration::from_secs(place);
                let now = start + Duration::from_secs(after);
                recovery
                    .network_is(is_reachable, "a:1", place, &route, &mut health, now)
                    .unwrap()
            };
            assert!(matches!(look(&mut recovery, false, 0), Step::Pause(_)));
            let next = recovery.after_pause(&mut Health::default()).unwrap();
            assert_eq!(next, Step::CheckNetwork);
            let mut next = look(&mut recovery, true, 10);
            if stands {
                assert_eq!(next, Step::Pause(Duration::from_secs(place)));
                let waits_for = recovery.waits_for().unwrap();
                assert_eq!(waits_for, "waiting for the network to come back");
                let after = recovery.after_pause(&mut Health::default()).unwrap();
                assert_eq!(after, Step::GoOnInLine);
                next = look(&mut recovery, true, 10 + place);
            }
            assert_eq!(next, Step::Ask);
            let last = recovery.take_notices().last();
            let expected = format!("🌐 Network back after {seconds}s — continuing.");
            assert!(matches!(last, Some(Notice::Line(line)) if line == expected));
            assert_eq!(recovery.part.network.waited, Duration::from_secs(seconds));
        }
    }

    #[test]
    fn try_again_logs_hermes_offline_text_for_llm_error() {
        use std::io;
        use std::sync::{Arc, Mutex};

        struct LogBuf(Arc<Mutex<Vec<u8>>>);
        impl io::Write for LogBuf {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let (mut recovery, mut health) = (Recovery::new(|| 0.0), Health::default());
        let route = Route::example();
        let error = LlmError::Unanswered {
            reason: LlmError::NO_NETWORK_USER,
            was_connected: false,
            is_timeout: false,
        };
        assert_eq!(
            error.to_string(),
            "ferrmes can't reach the model provider. You may be offline. Check your internet connection and try again."
        );
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || LogBuf(Arc::clone(&sink)))
            .finish();
        let _step = tracing::subscriber::with_default(subscriber, || {
            recovery.try_again(error, &route, &mut health)
        });
        let logged = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(
            logged.contains(
                "summary=Hermes can't reach the model provider. You may be offline. Check your internet connection and try again."
            ),
            "{logged}"
        );
        assert!(
            !logged.contains("ferrmes can't reach the model provider"),
            "{logged}"
        );
    }
}
