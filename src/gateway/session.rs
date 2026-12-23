//! One chat: its waiting messages, the turn that runs, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message and gives it to the agent. The chat
//! sends each step of the agent to all connections that watch it. The text and the waiting messages are in the
//! database. The memory has only what nobody needs after a restart.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use axum::extract::ws::Utf8Bytes;
use rusqlite::Transaction;
use serde::Serialize;
use serde_json::{Map, Value, value::to_raw_value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    Identity,
    agent::{Agent, AgentError, AgentEvent, ClientId, TurnEnd},
    health::{Health, Work},
    ids::{
        AdmissionId, Generation, Revision, Sequence, SessionId, SubmissionId, SubscriptionId,
        random_hex,
    },
    rpc::{Answer, Refusal},
    store::{
        Store, StoreError,
        chats::{self, StoredChat},
        queue::{self, Admission, Input},
        transcript,
    },
    unix_seconds,
    wire::{
        self, Event, EventParams, EventSource, PendingMessage, QueueInfo, Receipt,
        ReceiptWithResult, Snapshot, Status,
    },
};

/// The gateway tries again after these times when the database cannot take the result of a turn, as in Hermes.
const PAUSES_BEFORE_A_RESULT_IS_LOST: [Duration; 2] =
    [Duration::from_millis(500), Duration::from_secs(2)];

/// Sends text to one connection. A connection that does not read in time is closed.
#[derive(Clone)]
pub(super) struct Outbox {
    pub(super) client: ClientId,
    frames: mpsc::Sender<Utf8Bytes>,
    close: CancellationToken,
}

impl Outbox {
    pub(super) fn new(frames: mpsc::Sender<Utf8Bytes>, close: CancellationToken) -> Self {
        Self {
            client: ClientId::new(),
            frames,
            close,
        }
    }

    /// Adds the text to the queue of the connection.
    pub(super) fn send(&self, frame: Utf8Bytes) {
        if self.frames.try_send(frame).is_err() && !self.close.is_cancelled() {
            tracing::warn!("a client reads too slowly, so its connection is closed");
            self.hang_up();
        }
    }

    /// Ends the connection at once.
    pub(super) fn hang_up(&self) {
        self.close.cancel();
    }
}

/// What does not change during a chat.
pub(super) struct About {
    pub(super) id: SessionId,
    gateway: Arc<Identity>,
    model: Option<String>,
}

/// What the gateway gives to each chat.
#[derive(Clone)]
pub(super) struct Host {
    pub(super) store: Arc<Store>,
    pub(super) agent: Arc<Agent>,
    /// Knows how many turns run.
    pub(super) health: Arc<Health>,
    /// The gateway takes no more work. A running turn goes on.
    pub(super) closing: CancellationToken,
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
    /// The waiting messages do not run until the person sends a new one.
    is_held: bool,
    /// Whether a task works on the waiting messages.
    has_worker: bool,
    /// Somebody asked for work while a task worked already.
    looks_again: bool,
    /// The questions of the agent that wait for an answer, as the clients got them.
    prompts: Vec<Value>,
    /// The questions that go to a client as a request.
    asks: Vec<Value>,
}

struct Watcher {
    subscription: SubscriptionId,
    outbox: Outbox,
}

struct Running {
    started: Instant,
    /// When the agent last did something.
    last_sign: Instant,
    tool: Option<String>,
}

impl State {
    fn watcher(&self, outbox: &Outbox) -> Option<&Watcher> {
        self.watchers
            .iter()
            .find(|watcher| watcher.outbox.client == outbox.client)
    }

    fn is_running(&self) -> bool {
        self.pending
            .iter()
            .any(|message| message.status == Status::Started)
    }

    fn has_waiting_message(&self) -> bool {
        self.pending
            .iter()
            .any(|message| message.status == Status::Queued)
    }

    /// Keeps what a client needs that comes later than the event.
    fn note(&mut self, event: &AgentEvent) {
        let payload = || serde_json::from_str::<Value>(event.payload.get()).unwrap_or_default();
        if let Some(running) = &mut self.running {
            running.last_sign = Instant::now();
            match &*event.r#type {
                "tool.start" => running.tool = payload()["name"].as_str().map(str::to_owned),
                "tool.complete" => running.tool = None,
                _ => {}
            }
        }
        match &*event.r#type {
            "approval.request" | "clarify.request" => self.prompts.push(payload()),
            "approval.settled" | "clarify.settled" => {
                let settled = payload();
                self.prompts
                    .retain(|prompt| prompt["prompt_id"] != settled["prompt_id"]);
            }
            _ => {}
        }
    }

    /// The questions that wait, with the time that is left for each.
    fn prompts(&self) -> Vec<Value> {
        let mut prompts = self.prompts.clone();
        for prompt in &mut prompts {
            if let Some(end) = prompt["deadline_at"].as_f64() {
                prompt["remaining_s"] = (end - unix_seconds()).max(0.0).into();
            }
        }
        prompts
    }
}

impl Session {
    pub(super) fn new(chat: StoredChat, gateway: Arc<Identity>, host: Host) -> Self {
        Self {
            about: Arc::new(About {
                id: chat.id,
                gateway,
                model: chat.model,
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
                is_held: false,
                has_worker: false,
                looks_again: false,
                prompts: Vec::new(),
                asks: Vec::new(),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    ///
    /// `opened` is what the agent says about the chat.
    pub(super) async fn watch(
        &self,
        outbox: &Outbox,
        mut opened: Map<String, Value>,
        reads_messages: bool,
    ) -> Answer {
        let _ledger = self.ledger.lock().await;
        if reads_messages {
            opened.remove("messages_omitted");
            let chat = self.about.id.clone();
            let job = move |base: &Transaction<'_>| {
                let chat = chats::transcript(base, &chat)?;
                transcript::for_the_person(base, &chat)
            };
            let messages = self.host.store.read(job).await?;
            opened.insert("message_count".to_owned(), messages.len().into());
            opened.insert("messages".to_owned(), messages.into());
        }
        let mut state = self.state();
        if let Some(name) = opened.get("subscription_id").and_then(Value::as_str)
            && state.watcher(outbox).is_none()
        {
            state.watchers.push(Watcher {
                subscription: SubscriptionId::from(name.to_owned()),
                outbox: outbox.clone(),
            });
        }
        state.is_held = opened.get("queue_held") == Some(&true.into());
        let snapshot = Snapshot {
            running: state.is_running(),
            authority_epoch: self.host.store.epoch(),
            replay_epoch: &self.replay_epoch,
            last_sequence: state.sequence,
            revision: state.revision,
            execution_generation: state.generation,
            pending: self.pending(&state),
            open_requests: &state.asks,
        };
        if let Value::Object(snapshot) = serde_json::to_value(snapshot)? {
            opened.extend(snapshot);
        }
        // Only the agent knows the questions of a turn that got lost.
        let has_lost_turn = state
            .pending
            .iter()
            .any(|message| message.status == Status::Unknown);
        if !has_lost_turn {
            opened.insert("prompts".to_owned(), state.prompts().into());
        }
        Ok(to_raw_value(&opened)?)
    }

    pub(super) fn is_held(&self) -> bool {
        self.state().is_held
    }

    /// Ends the subscription of this connection. Returns whether the connection had it.
    pub(super) fn leave(&self, outbox: &Outbox, subscription: &SubscriptionId) -> bool {
        let mut state = self.state();
        let is_its_own = |watcher: &Watcher| {
            watcher.subscription == *subscription && watcher.outbox.client == outbox.client
        };
        let before = state.watchers.len();
        state.watchers.retain(|watcher| !is_its_own(watcher));
        state.watchers.len() < before
    }

    /// The connection has ended.
    pub(super) fn forget(&self, client: ClientId) {
        let mut state = self.state();
        state
            .watchers
            .retain(|watcher| watcher.outbox.client != client);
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
        if self.state().watcher(outbox).is_none() {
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
                queue::resolve_lost_turn(change, &about.id, &admission, generation, now)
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
    pub(super) async fn work(self: Arc<Self>) {
        {
            let mut state = self.state();
            self.publish_queue(&mut state, None);
            state.looks_again = true;
            if state.has_worker {
                return;
            }
            state.has_worker = true;
        }
        while let Some(message) = self.start_turn().await {
            let end = self.run(&message).await;
            self.end_turn(message, end).await;
        }
    }

    /// The waiting messages do not run until the person sends a new one.
    pub(super) fn hold(&self, is_held: bool) {
        self.state().is_held = is_held;
    }

    /// The agent changed the waiting messages in the database.
    pub(super) async fn reload(&self) {
        let _ledger = self.ledger.lock().await;
        let chat = self.about.id.clone();
        let read = self.host.store.read(move |base| -> Result<_, StoreError> {
            Ok((
                chats::numbers(base, &chat)?,
                queue::open_messages(base, &chat)?,
            ))
        });
        let (numbers, pending) = match read.await {
            Ok(read) => read,
            Err(error) => {
                let error = crate::with_causes(&error);
                tracing::error!(chat = %self.about.id, error, "the waiting messages cannot be read");
                return;
            }
        };
        let mut state = self.state();
        if let Some((generation, revision)) = numbers {
            (state.generation, state.revision) = (generation, revision);
        }
        state.pending = pending;
        self.publish_queue(&mut state, None);
    }

    /// Sends an event of the agent to the watchers.
    pub(super) fn hear(&self, event: &AgentEvent) {
        let mut state = self.state();
        state.note(event);
        let execution = event.admission_id.as_ref().zip(event.execution_generation);
        self.publish(&mut state, execution, &event.r#type, &event.payload);
        if event.r#type == "message.start" {
            self.publish_queue(&mut state, execution);
        }
    }

    /// Keeps the questions that the agent asks a client now.
    pub(super) fn keep_asks(&self, asks: Vec<Value>) {
        self.state().asks = asks;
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
            model: self.about.model.clone(),
            current_tool: running.tool.clone(),
            idle_s: tenths(running.last_sign),
        })
    }

    /// Takes the oldest waiting message, if one can run now.
    async fn start_turn(&self) -> Option<Admission> {
        loop {
            let has_work = {
                let mut state = self.state();
                state.looks_again = false;
                state.has_waiting_message()
            };
            let can_start = has_work && self.can_start().await;
            let _ledger = self.ledger.lock().await;
            let claimed = if can_start && !self.host.closing.is_cancelled() {
                let (chat, epoch) = (self.about.id.clone(), self.host.store.epoch());
                let job = move |change: &Transaction<'_>| queue::claim(change, epoch, &chat);
                self.host.store.write(job).await
            } else {
                Ok(None)
            };
            let claimed = claimed.unwrap_or_else(|refusal| {
                // A lost turn holds the messages after it, until the person decides.
                if !matches!(refusal, Refusal::UnknownExecution) {
                    let error = crate::with_causes(&refusal);
                    tracing::error!(chat = %self.about.id, error, "a waiting message cannot start");
                }
                None
            });
            let mut state = self.state();
            if let Some(message) = claimed {
                state.generation = message.generation.unwrap_or(state.generation);
                for pending in &mut state.pending {
                    if pending.id == message.id {
                        pending.clone_from(&message);
                    }
                }
                state.running = Some(Running {
                    started: Instant::now(),
                    last_sign: Instant::now(),
                    tool: None,
                });
                self.host.health.update(|status| status.active_agents += 1);
                return Some(message);
            }
            if !state.looks_again || self.host.closing.is_cancelled() {
                state.has_worker = false;
                return None;
            }
        }
    }

    /// Lets the agent do what must be done between two turns. Returns whether the next message can run now.
    async fn can_start(&self) -> bool {
        if self.runs_dry() {
            return true;
        }
        match self.host.agent.prepare(&self.about.id).await {
            Ok(can_start) => can_start,
            Err(AgentError::Refused { message, .. }) => {
                tracing::warn!(chat = %self.about.id, reason = message, "the chat pauses");
                false
            }
            // The turn then shows the same problem to the person.
            Err(_) => true,
        }
    }

    fn runs_dry(&self) -> bool {
        self.host.runs_dry.load(Ordering::Relaxed)
    }

    /// Lets the agent answer a message.
    async fn run(&self, message: &Admission) -> Result<TurnEnd, AgentError> {
        if self.runs_dry() {
            return Ok(TurnEnd::while_the_gateway_runs_dry(&message.id));
        }
        let turn = {
            let state = self.state();
            let watchers = state.watchers.iter();
            let watchers =
                watchers.map(|watcher| (watcher.outbox.client, watcher.subscription.clone()));
            let watchers = Vec::from_iter(watchers);
            self.host.agent.turn(&self.about.id, &message.id, &watchers)
        };
        match turn.await {
            Err(AgentError::Launch(problem)) => {
                let problem = crate::with_causes(&problem);
                Ok(TurnEnd::without_an_agent(&message.id, &problem))
            }
            end => end,
        }
    }

    /// Writes down how the turn ended, and tells the watchers.
    async fn end_turn(&self, message: Admission, end: Result<TurnEnd, AgentError>) {
        let ledger = self.ledger.lock().await;
        let end = match end {
            Ok(end) => {
                let end = Arc::new(end);
                match self.save(&message, &end).await {
                    Ok(()) => Some(end),
                    Err(error) => {
                        self.note_lost_result(&crate::with_causes(&error), &message)
                            .await;
                        None
                    }
                }
            }
            Err(error) => {
                self.note_lost_result(&crate::with_causes(&error), &message)
                    .await;
                None
            }
        };
        {
            let mut state = self.state();
            state.running = None;
            state.revision.advance();
            state.prompts.clear();
            let execution = message
                .generation
                .map(|generation| (&message.id, generation));
            if let Some(end) = &end {
                state.pending.retain(|pending| pending.id != message.id);
                self.publish(&mut state, execution, "message.complete", &end.complete);
            } else {
                for pending in &mut state.pending {
                    if pending.id == message.id {
                        pending.status = Status::Unknown;
                    }
                }
            }
            self.host.health.update(|status| status.active_agents -= 1);
            self.publish_queue(&mut state, execution);
        }
        drop(ledger);
        if end.is_some_and(|end| end.is_from_the_agent)
            && let Err(error) = self.host.agent.settled(&self.about.id, &message.id).await
        {
            let error = crate::with_causes(&error);
            tracing::warn!(chat = %self.about.id, error, "the agent did not finish after a turn");
        }
    }

    async fn save(&self, message: &Admission, end: &Arc<TurnEnd>) -> Result<(), StoreError> {
        let mut pauses = PAUSES_BEFORE_A_RESULT_IS_LOST.into_iter();
        loop {
            let (message, end) = (message.clone(), Arc::clone(end));
            let job = move |change: &Transaction<'_>| {
                queue::settle(change, &message, &end, unix_seconds())
            };
            let error = match self.host.store.write(job).await {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            let Some(pause) = pauses.next().filter(|_| error.can_pass()) else {
                return Err(error);
            };
            let error = crate::with_causes(&error);
            tracing::warn!(chat = %self.about.id, error, "the result of a turn is not saved yet");
            tokio::time::sleep(pause).await;
        }
    }

    /// Nobody knows what the turn did, or the database does not have its result. The person decides later about
    /// the messages that wait.
    async fn note_lost_result(&self, error: &str, message: &Admission) {
        tracing::error!(chat = %self.about.id, error, "the result of a turn is lost");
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

    fn publish_queue(&self, state: &mut State, execution: Option<(&AdmissionId, Generation)>) {
        let sequence = state.sequence.advance();
        let info = QueueInfo {
            stored_session_id: &self.about.id,
            pending: self.pending(state),
            authority_epoch: self.host.store.epoch(),
            desktop_protocol: wire::PROTOCOL,
            running: state.is_running(),
            queue_held: state.is_held,
            execution_generation: state.generation,
            revision: state.revision,
        };
        let frame = self.event(execution, sequence, "session.info", &info);
        send_to_watchers(state, frame);
    }

    /// Sends one event to all watchers. `execution` is the turn that made the event.
    fn publish(
        &self,
        state: &mut State,
        execution: Option<(&AdmissionId, Generation)>,
        kind: &str,
        payload: &impl Serialize,
    ) {
        let sequence = state.sequence.advance();
        let frame = self.event(execution, sequence, kind, payload);
        send_to_watchers(state, frame);
    }

    fn event(
        &self,
        execution: Option<(&AdmissionId, Generation)>,
        sequence: Sequence,
        kind: &str,
        payload: &impl Serialize,
    ) -> serde_json::Result<String> {
        let execution = execution.map(|(admission_id, execution_generation)| EventSource {
            authority_epoch: self.host.store.epoch(),
            execution_generation,
            admission_id,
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
