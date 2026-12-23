//! One chat: its text, its waiting messages, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message, asks the model, and
//! sends each step to all connections that watch the chat. The text and the waiting messages are in the
//! database. The memory has only what nobody needs after a restart.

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
use rusqlite::Transaction;
use serde::Serialize;
use serde_json::{Map, Value, json, value::to_raw_value};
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
    llm::{Answered, Ending, LlmClient, LlmError, Question},
    record::{self, Ended},
    rpc::{Answer, Refusal},
    store::{
        Store, StoreError,
        chats::{self, StoredChat},
        queue::{self, Admission, Input},
        transcript::{self, SavedRow},
    },
    turn::{Keep, Next, Stop, Turn, TurnEnd},
    unix_seconds,
    usage::ChatUsage,
    wire::{
        self, Event, EventParams, EventSource, ExecutionHandle, Notice, Outcome, PendingMessage,
        QueueInfo, Receipt, ReceiptWithResult, SessionRef, Snapshot, SnapshotInfo, Source, Status,
        StatusBar, TextDelta, TurnComplete, TurnStart, UsageUpdate,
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
    /// The chat of the database that has the messages.
    pub(super) transcript: SessionId,
    /// What the client asked for. A client that asks again with the same name must ask for the same.
    request: Map<String, Value>,
    pub(super) gateway: Arc<Identity>,
    source: String,
    cwd: Option<String>,
    /// Seconds from 1970.
    started_at: f64,
    /// The model server, or the reason why this chat cannot ask one.
    pub(super) route: Result<Route, String>,
}

/// What the gateway gives to each chat.
#[derive(Clone)]
pub(super) struct Host {
    pub(super) store: Arc<Store>,
    /// Knows how many turns run.
    pub(super) health: Arc<Health>,
    /// The gateway takes no more work. A running turn goes on.
    pub(super) closing: CancellationToken,
    /// The running turns end now.
    pub(super) stop: CancellationToken,
    /// The operator wants no new turns for now.
    pub(super) runs_dry: Arc<AtomicBool>,
}

pub(super) struct Session {
    about: Arc<About>,
    replay_epoch: String,
    host: Host,
    /// Whoever changes or reads the chat in the database holds this until the memory and the watchers know
    /// the same. So no watcher misses a change, and none sees it twice.
    ledger: tokio::sync::Mutex<()>,
    state: Mutex<State>,
}

struct State {
    sequence: Sequence,
    generation: Generation,
    revision: Revision,
    watchers: Vec<Watcher>,
    /// The messages without a result, as they are in the database.
    pending: Vec<Admission>,
    running: Option<Running>,
    /// Whether a task works on the waiting messages.
    has_worker: bool,
    usage: ChatUsage,
    /// The model server refused a request that asked for the number of tokens.
    server_counts_no_tokens: bool,
}

struct Watcher {
    subscription: SubscriptionId,
    outbox: Outbox,
}

struct Running {
    message: Admission,
    /// The question in the database.
    question: Option<SavedRow>,
    /// The number of messages before the question.
    before: u32,
    turn: Turn,
    cancel: CancellationToken,
    started: Instant,
    /// When the model last sent something.
    last_sign: Instant,
}

impl State {
    fn watcher(&self, outbox: &Outbox) -> Option<&Watcher> {
        self.watchers
            .iter()
            .find(|watcher| watcher.outbox.frames.same_channel(&outbox.frames))
    }

    fn is_running(&self) -> bool {
        self.pending
            .iter()
            .any(|message| message.status == Status::Started)
    }
}

impl Session {
    pub(super) fn new(
        chat: StoredChat,
        route: Result<Route, String>,
        gateway: Arc<Identity>,
        host: Host,
    ) -> Self {
        Self {
            about: Arc::new(About {
                id: chat.id,
                transcript: chat.transcript,
                request: chat.request,
                gateway,
                source: chat.source,
                cwd: chat.cwd,
                started_at: chat.started_at,
                route,
            }),
            replay_epoch: random_hex(),
            host,
            ledger: tokio::sync::Mutex::default(),
            state: Mutex::new(State {
                sequence: Sequence::default(),
                generation: chat.generation,
                revision: chat.revision,
                watchers: Vec::new(),
                pending: chat.pending,
                running: None,
                has_worker: false,
                usage: ChatUsage::default(),
                server_counts_no_tokens: false,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn route(&self) -> Option<&Route> {
        self.about.route.as_ref().ok()
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    pub(super) async fn watch(&self, outbox: &Outbox) -> Answer {
        let _ledger = self.ledger.lock().await;
        let chat = self.about.transcript.clone();
        let messages = self
            .host
            .store
            .read(move |base| transcript::for_the_person(base, &chat))
            .await?;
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
        let route = self.route();
        Ok(to_raw_value(&Snapshot {
            session_id: &self.about.id,
            stored_session_id: &self.about.id,
            subscription_id: subscription,
            messages: &messages,
            message_count: messages.len(),
            running: state.is_running(),
            authority_epoch: self.host.store.epoch(),
            replay_epoch: &self.replay_epoch,
            last_sequence: state.sequence,
            revision: state.revision,
            execution_generation: state.generation,
            pending: self.pending(&state),
            prompts: [],
            open_requests: [],
            pending_connection: None,
            todo_state: None,
            queue_held: false,
            info: SnapshotInfo {
                model: route.map(|route| route.model.as_str()),
                provider: route.map(|route| route.provider.as_str()),
                source: &self.about.source,
                profile_id: &self.about.gateway.profile_id,
                profile_name: &self.about.gateway.profile_name,
                desktop_protocol: wire::PROTOCOL,
                cwd: self.about.cwd.as_deref(),
                started_at: self.about.started_at,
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
            && self.about.source == Source::Oneshot.name()
            && let Some(running) = &state.running
        {
            running.cancel.cancel();
        }
    }

    /// Accepts a message. The same message a second time gives the same receipt.
    ///
    /// The caller sends the receipt to the client, and then runs [`Session::work`].
    pub(super) async fn submit(
        &self,
        outbox: &Outbox,
        request: SubmissionId,
        input: Input,
    ) -> Answer {
        if !self.is_watched_by(outbox) {
            return Err(Refusal::NotWatching);
        }
        let _ledger = self.ledger.lock().await;
        let epoch = self.host.store.epoch();
        let about = Arc::clone(&self.about);
        let (message, is_new) = self
            .host
            .store
            .write(move |change| {
                let principal = &about.gateway.principal_id;
                queue::admit(change, epoch, principal, &about.id, &request, &input)
            })
            .await?;
        let receipt = to_raw_value(&self.receipt(&message))?;
        if is_new {
            self.state().pending.push(message);
        }
        Ok(receipt)
    }

    /// Lets the chat go on after a turn whose gateway ended too early. The turn stays as it is.
    ///
    /// The caller sends the receipt to the client, and then runs [`Session::work`].
    pub(super) async fn resolve_lost_turn(
        &self,
        admission: AdmissionId,
        generation: Generation,
    ) -> Answer {
        let _ledger = self.ledger.lock().await;
        let about = Arc::clone(&self.about);
        let now = unix_seconds();
        let message = self
            .host
            .store
            .write(move |change| {
                let (chat, transcript) = (&about.id, &about.transcript);
                queue::resolve_lost_turn(change, chat, transcript, &admission, generation, now)
            })
            .await?;
        let mut state = self.state();
        let before = state.pending.len();
        state.pending.retain(|pending| pending.id != message.id);
        if state.pending.len() < before {
            state.revision.advance();
        }
        Ok(to_raw_value(&self.receipt(&message))?)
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
        while let Some(next) = self.start_turn().await {
            let Some(cancel) = next else {
                self.end_turn(|_, _| TurnEnd::while_the_gateway_runs_dry())
                    .await;
                continue;
            };
            let stop = tokio::select! {
                biased;
                () = cancel.cancelled() => Stop::Interrupted,
                stop = self.ask(&llm) => stop,
            };
            self.end_turn(|turn, route| turn.end(stop, route, Instant::now()))
                .await;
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
            r#ref: SessionRef {
                profile_id: &self.about.gateway.profile_id,
                session_id: &self.about.id,
            },
            instance_id: &self.about.gateway.instance_id,
            authority_epoch: self.host.store.epoch(),
            revision: state.revision,
            execution_generation: state.generation,
            execution_state: if state.is_running() {
                "running"
            } else {
                "idle"
            },
        })?)
    }

    /// The state of one message and, if asked for, the result of its turn.
    pub(super) async fn receipt_of(&self, admission: AdmissionId, with_result: bool) -> Answer {
        let chat = self.about.id.clone();
        let (message, result) = self
            .host
            .store
            .read(move |base| -> Result<_, Refusal> {
                let message = queue::find(base, &chat, &admission)?;
                let result = if with_result {
                    queue::result(base, &admission)?
                } else {
                    None
                };
                Ok((message, result))
            })
            .await?;
        let mut end = Map::new();
        if let Some(Value::Object(mut result)) = result {
            for name in ["result", "usage"] {
                end.extend(result.remove_entry(name));
            }
        }
        Ok(to_raw_value(&ReceiptWithResult {
            receipt: self.receipt(&message),
            end,
        })?)
    }

    /// The turn that runs, for a program that wants to know what the gateway waits for.
    pub(super) fn running_work(&self) -> Option<Work> {
        let state = self.state();
        let running = state.running.as_ref()?;
        let tenths = |since: Instant| (since.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        Some(Work {
            kind: "chat",
            session: chats::route_name(&self.about.id),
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
        Ok(to_raw_value(&self.state().usage.stats(self.route()))?)
    }

    /// Takes the oldest waiting message. Returns the way to stop its turn, or `Some(None)` if the operator
    /// wants no new turns, or `None` if no message waits.
    async fn start_turn(&self) -> Option<Option<CancellationToken>> {
        let _ledger = self.ledger.lock().await;
        let runs_dry = self.host.runs_dry.load(Ordering::Relaxed);
        let started = if self.host.closing.is_cancelled() {
            Ok(None)
        } else {
            let about = Arc::clone(&self.about);
            let (epoch, now) = (self.host.store.epoch(), unix_seconds());
            let job =
                move |change: &Transaction<'_>| record::start(change, epoch, &about, runs_dry, now);
            self.host.store.write(job).await
        };
        let started = started.unwrap_or_else(|refusal| {
            // A lost turn holds the messages after it, until the person decides.
            if !matches!(refusal, Refusal::UnknownExecution) {
                let error = crate::with_causes(&refusal);
                tracing::error!(chat = %self.about.id, error, "a waiting message cannot start");
            }
            None
        });
        let mut state = self.state();
        let Some(started) = started else {
            state.has_worker = false;
            return None;
        };
        let message = started.message;
        state.generation = message.generation.unwrap_or(state.generation);
        for pending in &mut state.pending {
            if pending.id == message.id {
                pending.clone_from(&message);
            }
        }
        let turn = Turn::new(started.chat);
        state.usage.start_turn();
        let start = TurnStart { turn_id: turn.id() };
        self.publish(&mut state, Some(&message), "message.start", &start);
        self.host.health.update(|status| status.active_agents += 1);
        let cancel = self.host.stop.child_token();
        self.publish_queue(&mut state, Some(&message));
        state.running = Some(Running {
            message,
            question: started.question,
            before: started.before,
            turn,
            cancel: cancel.clone(),
            started: Instant::now(),
            last_sign: Instant::now(),
        });
        Some((!runs_dry).then_some(cancel))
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
            self.publish(&mut state, Some(&running.message), "message.delta", &delta);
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
            self.publish_usage(&mut state, &running.message);
        }
        state.running = Some(running);
        next
    }

    /// Shows a line about the running turn, for example why it waits.
    fn tell(&self, text: &str) {
        let mut state = self.state();
        let running = state.running.take();
        let message = running.as_ref().map(|running| &running.message);
        let notice = Notice {
            kind: "lifecycle",
            text,
        };
        self.publish(&mut state, message, "status.update", &notice);
        state.running = running;
    }

    /// Writes down how the turn ended, and tells the watchers.
    async fn end_turn(&self, end: impl FnOnce(Turn, Option<&Route>) -> TurnEnd) {
        let ended = {
            let mut state = self.state();
            let Some(running) = state.running.take() else {
                return;
            };
            Arc::new(Ended {
                about: Arc::clone(&self.about),
                message: running.message,
                before: running.before,
                question: running.question,
                end: end(running.turn, self.route()),
                usage: state.usage.clone(),
                now: unix_seconds(),
            })
        };
        let _ledger = self.ledger.lock().await;
        let saved = {
            let ended = Arc::clone(&ended);
            let job = move |change: &Transaction<'_>| ended.save(change);
            self.host.store.write(job).await
        };
        let Ended { message, end, .. } = &*ended;
        let is_saved = saved.is_ok();
        let mut rows = match saved {
            Ok(rows) => rows,
            Err(error) => {
                self.note_lost_result(&error, message).await;
                None
            }
        };
        if let Some(rows) = &mut rows {
            rows["submission_id"] = json!(message.request);
        }
        let mut state = self.state();
        if is_saved {
            state.pending.retain(|pending| pending.id != message.id);
        } else {
            for pending in &mut state.pending {
                if pending.id == message.id {
                    pending.status = Status::Unknown;
                }
            }
        }
        state.revision.advance();
        self.publish_usage(&mut state, message);
        let text = end.closing_text();
        let (outcome, status) = match end.outcome {
            Outcome::Completed => ("completed", "complete"),
            Outcome::Failed => ("failed", "error"),
            Outcome::Interrupted => ("cancelled", "interrupted"),
        };
        let complete = TurnComplete {
            text: &text,
            content: &text,
            admission_id: &message.id,
            outcome,
            status,
            failure_reason: end.failure_reason,
            usage: StatusBar::from(&state.usage.snapshot(self.route())),
            persisted_turn: rows,
        };
        self.publish(&mut state, Some(message), "message.complete", &complete);
        if end.question == Keep::QuestionForThePerson {
            // Hermes starts a new agent, which counts from zero, so that the model never sees the question again.
            state.usage = ChatUsage::default();
        }
        self.host.health.update(|status| status.active_agents -= 1);
        self.publish_queue(&mut state, Some(message));
    }

    /// The answer is not in the database, for example because the disk is full. The person still sees it, and
    /// decides later about the messages that wait.
    async fn note_lost_result(&self, error: &StoreError, message: &Admission) {
        let error = crate::with_causes(error);
        tracing::error!(chat = %self.about.id, error, "the result of a turn cannot be saved");
        let message = message.clone();
        let job = move |change: &Transaction<'_>| queue::lose(change, &message);
        if let Err(error) = self.host.store.write(job).await {
            let error = crate::with_causes(&error);
            tracing::error!(chat = %self.about.id, error, "a lost turn cannot be marked");
        }
    }

    fn receipt<'a>(&'a self, message: &'a Admission) -> Receipt<'a> {
        Receipt::new(&self.about.gateway.profile_id, message)
    }

    fn pending<'a>(&'a self, state: &'a State) -> Vec<PendingMessage<'a>> {
        let profile_id = &self.about.gateway.profile_id;
        let pending = state.pending.iter();
        pending
            .map(|message| PendingMessage::new(profile_id, message))
            .collect()
    }

    fn publish_queue(&self, state: &mut State, message: Option<&Admission>) {
        let sequence = state.sequence.advance();
        let info = QueueInfo {
            stored_session_id: &self.about.id,
            pending: self.pending(state),
            authority_epoch: self.host.store.epoch(),
            desktop_protocol: wire::PROTOCOL,
            running: state.is_running(),
            queue_held: false,
            execution_generation: state.generation,
            revision: state.revision,
        };
        let frame = self.event(message, sequence, "session.info", &info);
        send_to_watchers(state, frame);
    }

    fn publish_usage(&self, state: &mut State, message: &Admission) {
        let numbers = state.usage.snapshot(self.route());
        let update = UsageUpdate {
            usage: StatusBar::from(&numbers),
            stats: numbers,
        };
        self.publish(state, Some(message), "session.usage", &update);
    }

    /// Sends one event to all watchers. `message` is the message whose turn made the event.
    fn publish(
        &self,
        state: &mut State,
        message: Option<&Admission>,
        kind: &'static str,
        payload: &impl Serialize,
    ) {
        let sequence = state.sequence.advance();
        let frame = self.event(message, sequence, kind, payload);
        send_to_watchers(state, frame);
    }

    fn event(
        &self,
        message: Option<&Admission>,
        sequence: Sequence,
        kind: &'static str,
        payload: &impl Serialize,
    ) -> serde_json::Result<String> {
        let execution = message.and_then(|message| {
            Some(EventSource {
                authority_epoch: self.host.store.epoch(),
                execution_generation: message.generation?,
                admission_id: &message.id,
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
