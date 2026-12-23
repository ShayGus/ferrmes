//! One chat: its text, its waiting messages, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message, asks the model, and
//! sends each step to all connections that watch the chat. The chat lives only in memory.

use std::{
    ops::ControlFlow,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use axum::extract::ws::Utf8Bytes;
use serde::Serialize;
use serde_json::value::to_raw_value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    Identity,
    config::Route,
    ids::{
        AdmissionId, Generation, Revision, Sequence, SessionId, SubmissionId, SubscriptionId,
        random_hex,
    },
    llm::{Ending, LlmClient, LlmError, Message, Role, TokenUsage},
    rpc::{Answer, Refusal},
    text::WireText,
    turn::{Retry, Stop, Turn, TurnEnd},
    unix_seconds,
    wire::{
        self, Event, EventParams, EventSource, ExecutionHandle, Notice, Outcome, PendingMessage,
        QueueInfo, Receipt, ReceiptWithResult, SessionRef, SessionUsage, Snapshot, SnapshotInfo,
        Source, Status, TextDelta, TurnComplete, TurnResult, TurnStart,
    },
};

const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_mins(1);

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

    /// Adds the text to the queue of the connection. Returns whether the connection still works.
    pub(super) fn send(&self, frame: Utf8Bytes) -> bool {
        let sent = self.frames.try_send(frame).is_ok();
        if !sent {
            self.close.cancel();
        }
        sent
    }
}

/// What does not change during a chat.
pub(super) struct About {
    pub(super) id: SessionId,
    pub(super) gateway: Arc<Identity>,
    pub(super) source: Source,
    pub(super) cwd: Option<String>,
    /// The model server, or the reason why this chat cannot ask one.
    pub(super) route: Result<Route, String>,
}

/// A message from a client.
pub(super) struct NewMessage {
    pub(super) submission_id: SubmissionId,
    /// What the person wrote.
    pub(super) text: WireText,
    /// What the model gets in this turn, if it is not the same. The chat keeps the text of the person.
    pub(super) text_for_model: Option<WireText>,
}

pub(super) struct Session {
    about: About,
    replay_epoch: String,
    /// Seconds from 1970.
    started_at: f64,
    /// Ends the running turn when the gateway stops.
    stop: CancellationToken,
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
    messages: Vec<Message>,
    usage: TokenUsage,
    last_usage: TokenUsage,
    calls: u64,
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
    pub(super) fn new(about: About, stop: CancellationToken) -> Self {
        Self {
            about,
            replay_epoch: random_hex(),
            started_at: unix_seconds(),
            stop,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    pub(super) fn watch(&self, outbox: &Outbox) -> Answer {
        let mut state = self.state();
        state
            .watchers
            .retain(|watcher| !watcher.outbox.frames.is_closed());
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

    /// Ends a subscription. Returns whether it existed.
    pub(super) fn leave(&self, subscription: &SubscriptionId) -> bool {
        let mut state = self.state();
        let before = state.watchers.len();
        state
            .watchers
            .retain(|watcher| watcher.subscription != *subscription);
        state.watchers.len() < before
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
            Some(place) if state.admissions[place].message.text == message.text => place,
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
        while let Some((messages, cancel)) = self.start_turn() {
            let stop = tokio::select! {
                biased;
                () = cancel.cancelled() => Stop::Interrupted,
                stop = self.ask(&llm, &messages) => stop,
            };
            self.end_turn(stop);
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

    pub(super) fn stats(&self) -> Answer {
        Ok(to_raw_value(&self.usage(&self.state()))?)
    }

    /// Takes the oldest waiting message. Returns the chat for the model, and the way to stop the turn.
    fn start_turn(&self) -> Option<(Vec<Message>, CancellationToken)> {
        let mut state = self.state();
        let waits = |admission: &Admission| matches!(admission.progress, Progress::Queued);
        let Some(place) = state.admissions.iter().position(waits) else {
            state.has_worker = false;
            return None;
        };
        let generation = state.generation.advance();
        state.admissions[place].progress = Progress::Started(generation);
        let turn = Turn::new();
        self.publish(
            &mut state,
            Some(place),
            "message.start",
            &TurnStart { turn_id: turn.id() },
        );
        let cancel = self.stop.child_token();
        state.running = Some(Running {
            admission: place,
            turn,
            cancel: cancel.clone(),
        });
        self.publish_queue(&mut state, Some(place));
        let question = |text: &WireText| Message {
            role: Role::User,
            content: text.readable().into(),
        };
        let NewMessage {
            text,
            text_for_model,
            ..
        } = &state.admissions[place].message;
        let asked = question(text_for_model.as_ref().unwrap_or(text));
        let written = question(text);
        let for_model = state.messages.iter().cloned().chain([asked]).collect();
        state.messages.push(written);
        Some((for_model, cancel))
    }

    /// Asks the model, and asks again after a problem that can pass.
    async fn ask(&self, llm: &LlmClient, messages: &[Message]) -> Stop {
        let route = match &self.about.route {
            Ok(route) => route,
            Err(problem) => return Stop::NoRoute(problem.clone()),
        };
        let mut pause = FIRST_PAUSE;
        let mut call = 1;
        loop {
            let answered = llm
                .answer(route, messages, |part| self.add_text(part))
                .await;
            let retry = match self.add_call(answered, call >= route.attempts.get()) {
                ControlFlow::Break(stop) => return stop,
                ControlFlow::Continue(retry) => retry,
            };
            let after = retry.after.unwrap_or(pause);
            self.tell(&format!(
                "⏳ {}. Next try in {} s",
                retry.problem,
                after.as_secs()
            ));
            tokio::time::sleep(after).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
            call += 1;
        }
    }

    fn add_text(&self, part: &str) {
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return;
        };
        let offset = running.turn.add_text(part);
        let delta = TextDelta {
            text: part,
            turn_id: running.turn.id(),
            segment: 0,
            offset,
        };
        self.publish(&mut state, Some(running.admission), "message.delta", &delta);
        state.running = Some(running);
    }

    fn add_call(
        &self,
        answered: Result<(Ending, TokenUsage), LlmError>,
        is_last: bool,
    ) -> ControlFlow<Stop, Retry> {
        let mut state = self.state();
        state.calls += 1;
        if let Ok((_, usage)) = &answered {
            state.usage += *usage;
            state.last_usage = *usage;
        }
        match &mut state.running {
            Some(running) => running.turn.add_call(answered, is_last),
            None => ControlFlow::Break(Stop::Interrupted),
        }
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
    fn end_turn(&self, stop: Stop) {
        let mut state = self.state();
        let Some(Running {
            admission: place,
            turn,
            ..
        }) = state.running.take()
        else {
            return;
        };
        let end = turn.end(stop, self.about.route.as_ref().ok());
        state.messages.push(end.added.clone());
        state.revision.advance();
        let usage = self.usage(&state);
        self.publish(&mut state, Some(place), "session.usage", &usage);
        let id = state.admissions[place].id.clone();
        let text = end.closing_text();
        let complete = TurnComplete {
            text: &text,
            content: &text,
            admission_id: &id,
            outcome: end.outcome,
            status: match end.outcome {
                Outcome::Completed => "complete",
                Outcome::Failed => "error",
                Outcome::Cancelled => "interrupted",
            },
            failure_reason: end.failure_reason,
        };
        // A client asks for the result as soon as it sees the last event, so the result comes first.
        let generation = state.generation;
        state.admissions[place].progress = Progress::Ended(generation, Box::new(end), state.usage);
        self.publish(&mut state, Some(place), "message.complete", &complete);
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

    fn usage<'a>(&'a self, state: &State) -> SessionUsage<'a> {
        let route = self.about.route.as_ref().ok();
        SessionUsage {
            tokens: state.usage.into(),
            api_calls: state.calls,
            last_prompt_tokens: state.last_usage.prompt_tokens,
            context_tokens: state.last_usage.total(),
            context_length: route.and_then(|route| route.context_length),
            model: route.map(|route| route.model.as_str()),
            provider: route.map(|route| route.provider.as_str()),
        }
    }

    fn result<'a>(&'a self, end: &'a TurnEnd, usage: TokenUsage) -> TurnResult<'a> {
        let route = self.about.route.as_ref().ok();
        TurnResult {
            final_response: &end.response,
            completed: end.outcome == Outcome::Completed,
            failed: end.outcome == Outcome::Failed,
            partial: end.is_partial,
            interrupted: end.outcome == Outcome::Cancelled,
            error: end.error.as_deref(),
            failure_reason: end.failure_reason,
            failure_retryable: end.can_retry,
            turn_exit_reason: end.exit_reason,
            messages: [&end.added],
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

fn send_to_watchers(state: &mut State, frame: serde_json::Result<String>) {
    match frame.map(Utf8Bytes::from) {
        Ok(frame) => state
            .watchers
            .retain(|watcher| watcher.outbox.send(frame.clone())),
        Err(error) => tracing::error!(%error, "an event could not be written as JSON"),
    }
}
