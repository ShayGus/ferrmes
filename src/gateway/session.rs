//! One chat: its text, its waiting messages, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message, asks the model, and
//! sends each step to all connections that watch the chat. The chat lives only in memory.

use std::{
    collections::BTreeSet,
    ops::ControlFlow,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use axum::extract::ws::Utf8Bytes;
use serde::Serialize;
use serde_json::{Map, Value, value::to_raw_value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    Identity,
    config::Route,
    health::{Health, Work},
    ids::{
        AdmissionId, Generation, Revision, Sequence, SessionId, SubmissionId, SubscriptionId,
        random_hex,
    },
    llm::{Answered, Ending, LlmClient, LlmError, Message, Question, Role},
    rpc::{Answer, Refusal},
    text::WireText,
    turn::{Keep, Next, Stop, Turn, TurnEnd},
    unix_seconds,
    usage::{ChatUsage, TokenUsage},
    wire::{
        self, Event, EventParams, EventSource, ExecutionHandle, Notice, Outcome, PendingMessage,
        QueueInfo, Receipt, ReceiptWithResult, RefusalNote, SessionRef, SessionUsage, ShownMessage,
        Snapshot, SnapshotInfo, Source, Status, StatusBar, TextDelta, TurnComplete, TurnResult,
        TurnStart, UsageUpdate,
    },
};

/// Sends text to one connection. A connection that does not read in time is closed.
#[derive(Clone)]
pub(super) struct Outbox {
    frames: mpsc::Sender<Utf8Bytes>,
    close: CancellationToken,
}

impl Outbox {
    pub(super) fn new(frames: mpsc::Sender<Utf8Bytes>, close: CancellationToken) -> Self {
        Self { frames, close }
    }

    /// Adds the text to the queue of the connection.
    pub(super) fn send(&self, frame: Utf8Bytes) {
        if self.frames.try_send(frame).is_err() {
            self.close.cancel();
        }
    }
}

/// What does not change during a chat.
pub(super) struct About {
    pub(super) id: SessionId,
    /// What the client asked for. A client that asks again with the same name must ask for the same.
    pub(super) request: Map<String, Value>,
    pub(super) gateway: Arc<Identity>,
    pub(super) source: Source,
    pub(super) cwd: Option<String>,
    /// The model server, or the reason why this chat cannot ask one.
    pub(super) route: Result<Route, String>,
}

/// What the gateway gives to each chat.
#[derive(Clone)]
pub(super) struct Host {
    /// Knows how many turns run.
    pub(super) health: Arc<Health>,
    /// The gateway takes no more work. A running turn goes on.
    pub(super) closing: CancellationToken,
    /// The running turns end now.
    pub(super) stop: CancellationToken,
    /// The operator wants no new turns for now.
    pub(super) runs_dry: Arc<AtomicBool>,
}

/// A message from a client.
#[derive(PartialEq)]
pub(super) struct NewMessage {
    pub(super) submission_id: SubmissionId,
    /// What the person wrote.
    pub(super) text: WireText,
    /// What the model gets in this turn, if it is not the same. The chat keeps the text of the person.
    pub(super) text_for_model: Option<WireText>,
    pub(super) options: MessageOptions,
}

/// What a client says about a message. A message that is sent again must say the same.
///
/// The options change what tools do. This port has no tools.
#[derive(PartialEq)]
pub(super) struct MessageOptions {
    /// Whether the client goes away after the answer.
    pub(super) is_finite: Option<bool>,
    pub(super) is_unattended: bool,
    pub(super) is_from_hermes: bool,
    pub(super) takes_many_questions: bool,
}

pub(super) struct Session {
    about: About,
    replay_epoch: String,
    /// Seconds from 1970.
    started_at: f64,
    host: Host,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    sequence: Sequence,
    generation: Generation,
    revision: Revision,
    watchers: Vec<Watcher>,
    admissions: Vec<Admission>,
    running: Option<Running>,
    /// Whether a task works on the waiting messages.
    has_worker: bool,
    messages: Vec<ShownMessage>,
    usage: ChatUsage,
    /// The model server refused a request that asked for the number of tokens.
    server_counts_no_tokens: bool,
}

struct Watcher {
    subscription: SubscriptionId,
    outbox: Outbox,
}

struct Admission {
    id: AdmissionId,
    message: NewMessage,
    progress: Progress,
}

enum Progress {
    Queued,
    Started(Generation),
    /// The last value is the tokens of the chat from its start to the end of this turn.
    Ended(Generation, Box<TurnEnd>, TokenUsage),
}

struct Running {
    /// The place of the message in `State::admissions`.
    admission: usize,
    turn: Turn,
    cancel: CancellationToken,
    started: Instant,
    /// When the model last sent something.
    last_sign: Instant,
}

impl Progress {
    fn status(&self) -> Status {
        match self {
            Self::Queued => Status::Queued,
            Self::Started(_) => Status::Started,
            Self::Ended(..) => Status::Terminal,
        }
    }

    fn generation(&self) -> Option<Generation> {
        match self {
            Self::Queued => None,
            Self::Started(generation) | Self::Ended(generation, ..) => Some(*generation),
        }
    }
}

impl State {
    fn watcher(&self, outbox: &Outbox) -> Option<&Watcher> {
        self.watchers
            .iter()
            .find(|watcher| watcher.outbox.frames.same_channel(&outbox.frames))
    }
}

impl Session {
    pub(super) fn new(about: About, host: Host) -> Self {
        Self {
            about,
            replay_epoch: random_hex(),
            started_at: unix_seconds(),
            host,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    pub(super) fn watch(&self, outbox: &Outbox) -> Answer {
        let mut state = self.state();
        let subscription = if let Some(watcher) = state.watcher(outbox) {
            watcher.subscription.clone()
        } else {
            let subscription = SubscriptionId::from(random_hex());
            state.watchers.push(Watcher {
                subscription: subscription.clone(),
                outbox: outbox.clone(),
            });
            subscription
        };
        let route = self.about.route.as_ref().ok();
        Ok(to_raw_value(&Snapshot {
            session_id: &self.about.id,
            stored_session_id: &self.about.id,
            subscription_id: subscription,
            messages: &state.messages,
            message_count: state.messages.len(),
            running: state.running.is_some(),
            authority_epoch: wire::AUTHORITY_EPOCH,
            replay_epoch: &self.replay_epoch,
            last_sequence: state.sequence,
            revision: state.revision,
            execution_generation: state.generation,
            pending: self.pending(&state),
            prompts: [],
            info: SnapshotInfo {
                model: route.map(|route| route.model.as_str()),
                provider: route.map(|route| route.provider.as_str()),
                source: self.about.source,
                profile_id: &self.about.gateway.profile_id,
                profile_name: &self.about.gateway.profile_name,
                desktop_protocol: wire::PROTOCOL,
                cwd: self.about.cwd.as_deref(),
                started_at: self.started_at,
            },
        })?)
    }

    /// Checks that a client which asks for this chat again asks for the same.
    pub(super) fn check_request(&self, request: &Map<String, Value>) -> Result<(), Refusal> {
        let first = &self.about.request;
        let names = first.keys().chain(request.keys());
        let changed: BTreeSet<_> = names
            .filter(|&name| first.get(name) != request.get(name))
            .map(String::as_str)
            .collect();
        if changed.is_empty() {
            Ok(())
        } else {
            Err(Refusal::ChangedRequest(Vec::from_iter(changed).join(", ")))
        }
    }

    pub(super) fn is_watched_by(&self, outbox: &Outbox) -> bool {
        self.state().watcher(outbox).is_some()
    }

    /// Ends the subscription of this connection. Returns whether the connection had it.
    pub(super) fn leave(&self, outbox: &Outbox, subscription: &SubscriptionId) -> bool {
        let mut state = self.state();
        let is_its_own = |watcher: &Watcher| {
            watcher.subscription == *subscription
                && watcher.outbox.frames.same_channel(&outbox.frames)
        };
        let before = state.watchers.len();
        state.watchers.retain(|watcher| !is_its_own(watcher));
        state.watchers.len() < before
    }

    /// The connection has ended.
    ///
    /// Nobody can come back for the answer to a single question from the command line, so its turn stops when
    /// the last client is gone.
    pub(super) fn forget(&self, outbox: &Outbox) {
        let mut state = self.state();
        let before = state.watchers.len();
        state
            .watchers
            .retain(|watcher| !watcher.outbox.frames.same_channel(&outbox.frames));
        if state.watchers.is_empty()
            && before > 0
            && self.about.source == Source::Oneshot
            && let Some(running) = &state.running
        {
            running.cancel.cancel();
        }
    }

    /// Accepts a message. The same message a second time gives the same receipt.
    ///
    /// The caller sends the receipt to the client, and then runs [`Session::work`].
    pub(super) fn submit(&self, outbox: &Outbox, message: NewMessage) -> Answer {
        let mut state = self.state();
        if state.watcher(outbox).is_none() {
            return Err(Refusal::NotWatching);
        }
        let known = state
            .admissions
            .iter()
            .position(|admission| admission.message.submission_id == message.submission_id);
        let place = match known {
            Some(place) if state.admissions[place].message == message => place,
            Some(_) => return Err(Refusal::AdmissionConflict),
            None => {
                let id = AdmissionId::from(random_hex());
                state.admissions.push(Admission {
                    id,
                    message,
                    progress: Progress::Queued,
                });
                state.admissions.len() - 1
            }
        };
        Ok(to_raw_value(&self.receipt(&state, place))?)
    }

    /// Tells the watchers about the waiting messages, and answers them until none is left.
    ///
    /// Returns at once when another call already answers them.
    pub(super) async fn work(self: Arc<Self>, llm: Arc<LlmClient>) {
        {
            let mut state = self.state();
            self.publish_queue(&mut state, None);
            if state.has_worker {
                return;
            }
            state.has_worker = true;
        }
        while let Some(cancel) = self.start_turn() {
            if self.host.runs_dry.load(Ordering::Relaxed) {
                self.end_turn(|_, _| TurnEnd::while_the_gateway_runs_dry());
                continue;
            }
            let stop = tokio::select! {
                biased;
                () = cancel.cancelled() => Stop::Interrupted,
                stop = self.ask(&llm) => stop,
            };
            self.end_turn(|turn, route| turn.end(stop, route, Instant::now()));
        }
    }

    /// Stops the running turn.
    pub(super) fn interrupt(&self, generation: Generation) -> Answer {
        let state = self.state();
        if state.generation != generation {
            return Err(Refusal::StaleGeneration);
        }
        if let Some(running) = &state.running {
            running.cancel.cancel();
        }
        Ok(to_raw_value(&ExecutionHandle {
            r#ref: self.reference(),
            instance_id: &self.about.gateway.instance_id,
            authority_epoch: wire::AUTHORITY_EPOCH,
            revision: state.revision,
            execution_generation: state.generation,
            execution_state: if state.running.is_some() {
                "running"
            } else {
                "idle"
            },
        })?)
    }

    /// The state of one message and, if asked for, the result of its turn.
    pub(super) fn receipt_of(&self, admission: &AdmissionId, with_result: bool) -> Answer {
        let state = self.state();
        let place = state
            .admissions
            .iter()
            .position(|known| known.id == *admission)
            .ok_or(Refusal::NotFound)?;
        let end = match &state.admissions[place].progress {
            Progress::Ended(_, end, usage) if with_result => Some((end, usage)),
            _ => None,
        };
        Ok(to_raw_value(&ReceiptWithResult {
            receipt: self.receipt(&state, place),
            result: end.map(|(end, usage)| self.result(end, *usage)),
            usage: end.map(|(end, _)| end.usage.into()),
        })?)
    }

    /// The turn that runs, for a program that wants to know what the gateway waits for.
    pub(super) fn running_work(&self) -> Option<Work> {
        let state = self.state();
        let running = state.running.as_ref()?;
        let tenths = |since: Instant| (since.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        Some(Work {
            kind: "chat",
            session: format!("agent:main:local:dm:{}", self.about.id),
            pid: std::process::id(),
            elapsed_s: tenths(running.started),
            model: self
                .about
                .route
                .as_ref()
                .ok()
                .map(|route| route.model.clone()),
            current_tool: None,
            idle_s: tenths(running.last_sign),
        })
    }

    pub(super) fn stats(&self) -> Answer {
        Ok(to_raw_value(
            &self.state().usage.stats(self.about.route.as_ref().ok()),
        )?)
    }

    /// Takes the oldest waiting message. Returns the way to stop its turn.
    fn start_turn(&self) -> Option<CancellationToken> {
        let mut state = self.state();
        let waits = |admission: &Admission| matches!(admission.progress, Progress::Queued);
        let waiting = state.admissions.iter().position(waits);
        let Some(place) = waiting.filter(|_| !self.host.closing.is_cancelled()) else {
            state.has_worker = false;
            return None;
        };
        let generation = state.generation.advance();
        state.admissions[place].progress = Progress::Started(generation);
        // Hermes removes the space around each message.
        let question = |text: &WireText| Message::new(Role::User, text.readable().trim());
        let message = &state.admissions[place].message;
        let written = question(&message.text);
        let asked = message.text_for_model.as_ref().map(question);
        let chat = state
            .messages
            .iter()
            .filter(|shown| shown.refusal.is_none())
            .map(|shown| shown.message.clone())
            .chain([asked.unwrap_or_else(|| written.clone())]);
        let turn = Turn::new(chat);
        state.messages.push(written.into());
        state.usage.start_turn();
        self.publish(
            &mut state,
            Some(place),
            "message.start",
            &TurnStart { turn_id: turn.id() },
        );
        self.host.health.update(|status| status.active_agents += 1);
        let cancel = self.host.stop.child_token();
        state.running = Some(Running {
            admission: place,
            turn,
            cancel: cancel.clone(),
            started: Instant::now(),
            last_sign: Instant::now(),
        });
        self.publish_queue(&mut state, Some(place));
        Some(cancel)
    }

    /// Asks the model until the answer is complete, and asks again after a problem that can pass.
    async fn ask(&self, llm: &LlmClient) -> Stop {
        let route = match &self.about.route {
            Ok(route) => route,
            Err(problem) => return Stop::NoRoute(problem.clone()),
        };
        while let Some(mut question) = self.next_question() {
            let on_text = |part: &str| self.add_text(part);
            let mut answered = llm.answer(route, &question, on_text).await;
            if question.with_usage && answered.as_ref().is_err_and(LlmError::rejects_usage) {
                self.state().server_counts_no_tokens = true;
                question.with_usage = false;
                answered = llm.answer(route, &question, on_text).await;
            }
            match self.add_answer(answered, route) {
                ControlFlow::Break(stop) => {
                    if matches!(stop, Stop::Refused(_)) {
                        // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                        self.tell(
                            "⚠️ The model declined to respond to this request (safety refusal).",
                        );
                    }
                    return stop;
                }
                ControlFlow::Continue(Next::GoOn) => {}
                ControlFlow::Continue(Next::Retry { problem, after }) => {
                    self.tell(&format!("⏳ {problem}. Next try in {} s", after.as_secs()));
                    tokio::time::sleep(after).await;
                }
            }
        }
        Stop::Interrupted
    }

    /// Starts a request of the running turn.
    fn next_question(&self) -> Option<Question> {
        let mut state = self.state();
        let with_usage = !state.server_counts_no_tokens;
        let (messages, max_tokens) = state.running.as_mut()?.turn.ask(Instant::now());
        Some(Question {
            messages,
            max_tokens,
            with_usage,
        })
    }

    fn add_text(&self, part: &str) {
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return;
        };
        running.last_sign = Instant::now();
        if let Some((text, offset)) = running.turn.add_text(part) {
            let delta = TextDelta {
                text: &text,
                turn_id: running.turn.id(),
                segment: 0,
                offset,
            };
            self.publish(&mut state, Some(running.admission), "message.delta", &delta);
        }
        state.running = Some(running);
    }

    fn add_answer(
        &self,
        answered: Result<Answered, LlmError>,
        route: &Route,
    ) -> ControlFlow<Stop, Next> {
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return ControlFlow::Break(Stop::Interrupted);
        };
        if let Ok(answer) = &answered
            && answer.ending == Ending::Finished
        {
            state
                .usage
                .add(answer.usage, running.turn.waited(Instant::now()));
        }
        let calls = running.turn.calls();
        let next = running.turn.add_answer(answered, route);
        if running.turn.calls() > calls {
            self.publish_usage(&mut state, running.admission);
        }
        state.running = Some(running);
        next
    }

    /// Shows a line about the running turn, for example why it waits.
    fn tell(&self, text: &str) {
        let mut state = self.state();
        let place = state.running.as_ref().map(|running| running.admission);
        self.publish(
            &mut state,
            place,
            "status.update",
            &Notice {
                kind: "lifecycle",
                text,
            },
        );
    }

    /// Writes down how the turn ended, and tells the watchers.
    fn end_turn(&self, end: impl FnOnce(Turn, Option<&Route>) -> TurnEnd) {
        let mut state = self.state();
        let Some(Running {
            admission: place,
            turn,
            ..
        }) = state.running.take()
        else {
            return;
        };
        let end = end(turn, self.about.route.as_ref().ok());
        if end.question == Keep::Nothing {
            state.messages.pop();
        } else if let Some(question) = state.messages.last_mut() {
            question.message.append(&end.after_question);
            let is_refused = end.question == Keep::QuestionForThePerson;
            question.refusal = is_refused.then(RefusalNote::new);
        }
        let added = end.added.iter().cloned().map(ShownMessage::from);
        state.messages.extend(added);
        state.revision.advance();
        self.publish_usage(&mut state, place);
        let id = state.admissions[place].id.clone();
        let text = end.closing_text();
        let (outcome, status) = match end.outcome {
            Outcome::Completed => ("completed", "complete"),
            Outcome::Failed => ("failed", "error"),
            Outcome::Interrupted => ("cancelled", "interrupted"),
        };
        let complete = TurnComplete {
            text: &text,
            content: &text,
            admission_id: &id,
            outcome,
            status,
            failure_reason: end.failure_reason,
            usage: StatusBar::from(&self.usage(&state)),
        };
        // A client asks for the result as soon as it sees the last event, so the result comes first.
        let generation = state.generation;
        let tokens = state.usage.tokens();
        state.admissions[place].progress = Progress::Ended(generation, Box::new(end), tokens);
        self.publish(&mut state, Some(place), "message.complete", &complete);
        self.host.health.update(|status| status.active_agents -= 1);
        self.publish_queue(&mut state, Some(place));
    }

    fn reference(&self) -> SessionRef<'_> {
        SessionRef {
            profile_id: &self.about.gateway.profile_id,
            session_id: &self.about.id,
        }
    }

    fn receipt<'a>(&'a self, state: &'a State, place: usize) -> Receipt<'a> {
        let admission = &state.admissions[place];
        Receipt {
            admission_id: &admission.id,
            r#ref: self.reference(),
            sequence: place + 1,
            status: admission.progress.status(),
            outcome: match &admission.progress {
                Progress::Ended(_, end, _) => Some(end.outcome),
                Progress::Queued | Progress::Started(_) => None,
            },
            authority_epoch: wire::AUTHORITY_EPOCH,
            execution_generation: admission.progress.generation(),
        }
    }

    /// The messages that wait or run.
    fn pending<'a>(&'a self, state: &'a State) -> Vec<PendingMessage<'a>> {
        state
            .admissions
            .iter()
            .enumerate()
            .filter(|(_, admission)| !matches!(admission.progress, Progress::Ended(..)))
            .map(|(place, admission)| PendingMessage {
                receipt: self.receipt(state, place),
                input_id: &admission.message.submission_id,
                text: &admission.message.text,
            })
            .collect()
    }

    fn publish_queue(&self, state: &mut State, place: Option<usize>) {
        let sequence = state.sequence.advance();
        let info = QueueInfo {
            stored_session_id: &self.about.id,
            pending: self.pending(state),
            authority_epoch: wire::AUTHORITY_EPOCH,
            desktop_protocol: wire::PROTOCOL,
            running: state.running.is_some(),
            execution_generation: state.generation,
            revision: state.revision,
        };
        let frame = self.event(state, place, sequence, "session.info", &info);
        send_to_watchers(state, frame);
    }

    fn publish_usage(&self, state: &mut State, place: usize) {
        let numbers = self.usage(state);
        let update = UsageUpdate {
            usage: StatusBar::from(&numbers),
            stats: numbers,
        };
        self.publish(state, Some(place), "session.usage", &update);
    }

    /// Sends one event to all watchers. `place` is the message that the event is about.
    fn publish(
        &self,
        state: &mut State,
        place: Option<usize>,
        kind: &'static str,
        payload: &impl Serialize,
    ) {
        let sequence = state.sequence.advance();
        let frame = self.event(state, place, sequence, kind, payload);
        send_to_watchers(state, frame);
    }

    fn event(
        &self,
        state: &State,
        place: Option<usize>,
        sequence: Sequence,
        kind: &'static str,
        payload: &impl Serialize,
    ) -> serde_json::Result<String> {
        let execution = place.and_then(|place| {
            let admission = &state.admissions[place];
            Some(EventSource {
                authority_epoch: wire::AUTHORITY_EPOCH,
                execution_generation: admission.progress.generation()?,
                admission_id: &admission.id,
            })
        });
        serde_json::to_string(&Event::from(EventParams {
            execution,
            r#type: kind,
            session_id: &self.about.id,
            payload,
            replay_epoch: &self.replay_epoch,
            seq: sequence,
        }))
    }

    fn usage(&self, state: &State) -> SessionUsage<'_> {
        state.usage.snapshot(self.about.route.as_ref().ok())
    }

    fn result<'a>(&'a self, end: &'a TurnEnd, usage: TokenUsage) -> TurnResult<'a> {
        let route = self.about.route.as_ref().ok();
        TurnResult {
            final_response: &end.response,
            completed: end.outcome == Outcome::Completed,
            failed: end.outcome == Outcome::Failed,
            partial: end.is_partial,
            interrupted: end.outcome == Outcome::Interrupted,
            error: end.error.as_deref(),
            failure_reason: end.failure_reason,
            failure_retryable: end.can_retry,
            turn_exit_reason: end.exit_reason,
            messages: &end.added,
            history_offset: 0,
            session_id: &self.about.id,
            model: route.map(|route| route.model.as_str()),
            provider: route.map(|route| route.provider.as_str()),
            api_calls: end.calls,
            tokens: usage.into(),
            estimated_cost_usd: 0.0,
            cost_status: "unknown",
            cost_source: "none",
        }
    }
}

fn send_to_watchers(state: &State, frame: serde_json::Result<String>) {
    match frame.map(Utf8Bytes::from) {
        Ok(frame) => {
            // A connection that ends leaves the chat itself, see `Session::forget`.
            for watcher in &state.watchers {
                watcher.outbox.send(frame.clone());
            }
        }
        Err(error) => tracing::error!(%error, "an event could not be written as JSON"),
    }
}
