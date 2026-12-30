//! One chat: its text, its waiting messages, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message, asks the model, and
//! sends each step to all connections that watch the chat. The text of the chat is in `state.db`, and the session
//! reads it from there each time. The waiting messages live only in memory.

use std::{
    collections::BTreeSet,
    iter, mem,
    ops::{ControlFlow, RangeInclusive},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use axum::extract::ws::Utf8Bytes;
use chrono::Local;
use ferrmes_prompt::SESSION_EPOCH_KEY;
use ferrmes_storage::{NextPart, Notices, Store, StoreError, TurnQuestion, TurnUsage};
use ferrmes_tools::{LoggedRow, ToolRoundEnd};
use ferrmes_types::{
    BatchMessage, Message as SavedMessage, MessageId, MessageUid, ModelConfig,
    NewMessage as NewRow, Route as SavedRoute, Session as SavedSession, SessionId as SavedId,
    Timestamp,
};
use serde::Serialize;
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use tokio::{sync::Notify, task::spawn_blocking};
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use self::row::{Activity, Close};
use super::{
    Identity,
    agent::{Before, ChatAgent, ChatBefore, ForTurn, SavedHead, ToSave, ToolTurn},
    config::Route,
    dialect::Thinking,
    ids::{
        AdmissionId, Generation, Revision, Sequence, SessionId, SubmissionId, SubscriptionId,
        random_hex,
    },
    llm::{
        AnswerForm, Answered, Ending, LlmClient, LlmError, Message, Part as AnswerPart, Question,
        Role,
    },
    network,
    outbox::Outbox,
    recovery::{Health, Notice, Sent, Step},
    rpc::{Answer, Refusal},
    saved,
    storage::{Storage, StorageError},
    text::WireText,
    tool_calls,
    turn::{Added, GATEWAY_RESTARTS, GATEWAY_STOPS, Kept, Stop, Turn, TurnEnd},
    usage::{self, ChatUsage, TokenUsage},
    wire::{
        self, CallBegins, Event, EventParams, EventSource, ExecutionHandle, Line, Now, Outcome,
        PendingMessage, Printed, QueueInfo, Receipt, ReceiptWithResult, SavedTurn, SavedTurnEvent,
        SessionRef, SessionUsage, Snapshot, SnapshotInfo, Status, StatusBar, StepStart, TextDelta,
        TextEnd, TurnComplete, TurnResult, TurnStart, UsageUpdate, WholeText,
    },
};

mod row;

pub(super) use row::finish_old_closes;

/// How often a client that opens a chat reads it again because it changed on the way, as in Hermes.
const READS: usize = 8;

/// Hermes does not treat these as a new event of the chat. A resume does not read again for one of them.
fn is_part_of_an_answer(kind: &str) -> bool {
    matches!(kind, "message.delta" | "reasoning.delta" | "thinking.delta")
}
/// The pauses of a turn that cannot start because the file does not take a change, as in Hermes.
const PAUSES_AT_THE_START: RangeInclusive<Duration> =
    Duration::from_millis(250)..=Duration::from_secs(5);
/// The same for a full disk, which seldom gets space by itself.
const PAUSES_OF_FULL_DISK: RangeInclusive<Duration> =
    Duration::from_secs(2)..=Duration::from_secs(30);
/// The pauses of a turn that cannot end for the same reason, as in Hermes.
const PAUSES_AT_THE_END: [Duration; 2] = [Duration::from_millis(500), Duration::from_secs(2)];
/// How often a turn that waits or runs a tool says that it still works.
const SIGN_OF_LIFE: Duration = Duration::from_secs(30);

/// What does not change during a chat.
pub(super) struct About {
    pub(super) id: SessionId,
    pub(super) saved_id: SavedId,
    /// The part of the chat that has its messages now. A chat that starts new gets the next one.
    pub(super) part: Part,
    /// What the client asked for. A client that asks again with the same name must ask for the same.
    pub(super) request: Request,
    pub(super) gateway: Arc<Identity>,
    /// The owner stored in the chat's open record (`principal_id`), kept across turns and resets.
    pub(super) owner: String,
    /// The kind of program that made the chat.
    pub(super) source: String,
    pub(super) cwd: Option<String>,
    /// The model server, or the reason why this chat cannot ask one.
    pub(super) route: Result<Route, String>,
    /// Without it, the chat has no tools and no system text.
    pub(super) agent: Option<Arc<ChatAgent>>,
}

#[derive(Clone)]
pub(super) struct Part {
    pub(super) id: SavedId,
    /// Seconds from 1970.
    pub(super) started_at: f64,
}

/// The request for a chat.
pub(super) enum Request {
    Known(Map<String, Value>),
    /// The chat is from an earlier run, and the file has only a part of the request.
    FromFile {
        source: String,
        model: Option<String>,
        cwd: Option<String>,
    },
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
/// The options change what tools do.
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
    storage: Arc<Storage>,
    replay_epoch: String,
    /// No new turn starts, because the gateway stops.
    drain: CancellationToken,
    /// Ends the running turn when the gateway stops.
    halt: Arc<Halt>,
    /// Tells the gateway that a turn began or ended.
    turns_changed: Arc<Notify>,
    state: Mutex<State>,
    /// Runs inside a resume read, after the open has started and before the rows are read.
    #[cfg(test)]
    during_read: Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
}

struct State {
    part: Part,
    sequence: Sequence,
    /// The newest event that is not a part of an answer. A resume reads again when this moves.
    durable: Sequence,
    generation: Generation,
    revision: Revision,
    watchers: Vec<Watcher>,
    admissions: Vec<Admission>,
    running: Option<Running>,
    /// Whether a task works on the waiting messages.
    has_worker: bool,
    /// A message was taken, and its end is not settled yet. Also true while the end waits for space on the disk, and
    /// while the chat gets its next part.
    is_claimed: bool,
    /// The chat with the last turn, if the file did not take that turn. The next turn uses it, as in Hermes.
    kept: Option<Vec<Message>>,
    usage: ChatUsage,
    /// The model server refused a request that asked for the number of tokens.
    server_counts_no_tokens: bool,
    /// Tools ran since the last text for the clients.
    needs_break: bool,
    thoughts: Thoughts,
    /// What the chat knows about its model server. During a turn, the turn has it.
    health: Health,
    activity: Activity,
    /// The last client closed the chat, and it did not end yet.
    close: Option<Arc<Close>>,
}

/// What the requests of the chat say about thoughts, after the model server refused what the settings say.
#[derive(Default)]
struct Thoughts {
    allowed: Option<Thinking>,
    /// The model cannot answer without thoughts.
    are_needed: bool,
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
    Ended(Generation, Box<Ended>),
}

/// What stays of a turn for the clients.
struct Ended {
    end: TurnEnd,
    /// The part of the chat that has the turn.
    part: SavedId,
    /// The question, if the model got another text than the person wrote.
    question: Option<Value>,
    /// The messages after the question.
    messages: Vec<Value>,
    /// The number of messages that the model had before the question.
    history: usize,
    saved: Saved,
    /// The tokens of the chat since the gateway started, up to the end of this turn.
    usage: TokenUsage,
    /// The disk is full, so the file does not have the end of the turn yet.
    storage_warning: Option<String>,
}

/// What the file has of a turn.
#[derive(Default)]
struct Saved {
    turn: Option<SavedTurn>,
    /// Why the file does not have all of it.
    problem: Option<&'static str>,
    /// The model does not get the question any more, because it did not want to answer.
    is_hidden: bool,
}

/// The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
fn log_the_interrupt() {
    tracing::info!(target: "run_agent", parent: None, "Interrupt requested (hard)");
}

/// Ends all turns when the gateway stops.
#[derive(Default)]
pub(super) struct Halt {
    token: CancellationToken,
    notice: OnceLock<&'static str>,
}

impl Halt {
    pub(super) fn end_turns(&self, starts_again: bool) {
        self.notice.get_or_init(|| {
            if starts_again {
                GATEWAY_RESTARTS
            } else {
                GATEWAY_STOPS
            }
        });
        self.token.cancel();
    }

    /// What a person reads about a turn that this ended.
    fn notice(&self) -> Option<&'static str> {
        self.notice.get().copied()
    }

    /// What the model reads about a tool that a stop ended. The texts are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    fn reason(&self) -> &'static str {
        if self.token.is_cancelled() {
            "gateway shutdown"
        } else {
            "explicit stop requested"
        }
    }
}

/// The end of a turn that the file does not have yet.
struct Settlement {
    admission: AdmissionId,
    /// Says that the gateway stopped the turn.
    stop_note: Option<Arc<(i64, BatchMessage)>>,
}

impl Saved {
    fn has_the_answer(&self) -> bool {
        let turn = self.turn.as_ref();
        turn.is_some_and(|turn| turn.final_assistant_row_id.is_some())
    }
}

struct Running {
    /// The place of the message in `State::admissions`.
    admission: usize,
    /// The row of the question and its text there, if the file took it.
    question: Option<(MessageId, Arc<str>)>,
    /// The name of the question in all its rows.
    question_uid: MessageUid,
    /// The last row before the question, or zero.
    last_row: i64,
    /// The chat ended with a message of the person, so the model gets the question as a part of it.
    is_in_older_question: bool,
    /// The chat before the question.
    history: Vec<Message>,
    /// For the model, after the question: the person now uses another kind of program.
    note: Option<String>,
    /// The start of each request.
    system: Option<Arc<str>>,
    tools: Arc<[Value]>,
    turn: Turn,
    cancel: CancellationToken,
    /// A person stopped the turn, or their program ended.
    is_stopped: bool,
    /// Says that the gateway stopped the turn.
    stop_notice: Option<&'static str>,
    began: Instant,
    /// When the model sent something, or was asked.
    heard: tokio::time::Instant,
}

impl Thoughts {
    fn for_request(&self, route: Option<&Route>, is_off_once: bool) -> Thinking {
        if is_off_once && !self.are_needed {
            return Thinking::Off;
        }
        let of_settings = route.map(|route| &route.thinking);
        let usual = self.allowed.as_ref().or(of_settings);
        usual.cloned().unwrap_or(Thinking::Unsaid)
    }
}

impl Running {
    /// Stops the turn for a person, if the gateway did not stop it before.
    fn stop(&mut self, halt: &Halt) {
        self.is_stopped |= !halt.token.is_cancelled();
        self.cancel.cancel();
    }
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
            Self::Started(generation) | Self::Ended(generation, _) => Some(*generation),
        }
    }
}

impl State {
    fn watcher(&self, outbox: &Outbox) -> Option<&Watcher> {
        self.watchers
            .iter()
            .find(|watcher| watcher.outbox.is(outbox))
    }

    fn has_waiting_message(&self) -> bool {
        let mut admissions = self.admissions.iter();
        admissions.any(|admission| matches!(admission.progress, Progress::Queued))
    }
}

impl Session {
    pub(super) fn new(
        about: About,
        turns: (Generation, Revision),
        storage: Arc<Storage>,
        drain: CancellationToken,
        halt: Arc<Halt>,
        turns_changed: Arc<Notify>,
    ) -> Self {
        Self {
            state: Mutex::new(State {
                part: about.part.clone(),
                sequence: Sequence::default(),
                durable: Sequence::default(),
                generation: turns.0,
                revision: turns.1,
                watchers: Vec::new(),
                admissions: Vec::new(),
                running: None,
                has_worker: false,
                is_claimed: false,
                kept: None,
                usage: ChatUsage::default(),
                server_counts_no_tokens: false,
                needs_break: false,
                thoughts: Thoughts::default(),
                health: Health::default(),
                activity: Activity::default(),
                close: None,
            }),
            about,
            storage,
            replay_epoch: random_hex(),
            drain,
            halt,
            turns_changed,
            #[cfg(test)]
            during_read: Mutex::new(None),
        }
    }

    /// The next resume read calls this before it reads the rows. Tests use it for a change that lands in that window.
    #[cfg(test)]
    pub(super) fn during_read(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self
            .during_read
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(std::sync::Arc::new(hook));
    }

    /// Moves the durable mark, as a finished event during a resume read does.
    #[cfg(test)]
    pub(super) fn advance_durable(&self) {
        let mut state = self.state();
        state.durable = state.sequence.advance();
    }

    /// Moves only the event count, as a part of an answer does. A resume does not read again for this.
    #[cfg(test)]
    pub(super) fn advance_answer_part(&self) {
        self.state().sequence.advance();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn id(&self) -> &SessionId {
        &self.about.id
    }

    pub(super) fn started_at(&self) -> f64 {
        self.state().part.started_at
    }

    /// Whether a turn runs or waits. A turn that heard nothing for too long does not count.
    pub(super) fn has_work(&self, is_too_long: impl Fn(Duration) -> bool) -> bool {
        let state = self.state();
        match &state.running {
            Some(running) => !is_too_long(running.heard.elapsed()),
            None => state.has_worker,
        }
    }

    /// Whether the end of the gateway has to wait for this chat, as `_drain_work_counts` of Hermes says.
    pub(super) fn has_claim(&self) -> bool {
        self.state().is_claimed
    }

    /// The time since the running turn began, and the time since the model sent something or was asked.
    pub(super) fn running_for(&self) -> Option<(Duration, Duration)> {
        let state = self.state();
        let running = state.running.as_ref()?;
        Some((running.began.elapsed(), running.heard.elapsed()))
    }

    pub(super) fn model(&self) -> Option<&str> {
        self.about.route.as_ref().ok().map(|route| &*route.model)
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    pub(super) async fn watch(&self, outbox: &Outbox) -> Answer {
        for _ in 0..READS {
            let (before, id) = {
                let state = self.state();
                // Parts of an answer do not move this. A finished event during the read makes it read again.
                (state.durable, state.part.id.clone())
            };
            let first = self.about.saved_id.clone();
            #[cfg(test)]
            let during = self
                .during_read
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let found = self.storage.read(move |reader| {
                #[cfg(test)]
                if let Some(during) = &during {
                    during();
                }
                Ok((reader.shown_messages(&id)?, reader.session(&first)?))
            });
            // Another program can remove a chat that the gateway has open.
            let (Some(messages), Some(saved)) = found.await? else {
                // Hermes answers not_found when the chat is gone, including one removed during this read.
                return Err(Refusal::NotFound);
            };
            let messages = messages
                .iter()
                .map(saved::shown)
                .collect::<serde_json::Result<Vec<_>>>()?;
            let answer = {
                let state = self.state();
                // A client gets each change in this answer or in an event after it.
                let is_new = state.durable == before;
                is_new.then(|| self.snapshot(state, outbox, messages, &saved))
            };
            if let Some(answer) = answer {
                let (answer, close) = answer?;
                if let Some(close) = close {
                    self.forget_close(&close).await;
                }
                return Ok(answer);
            }
        }
        Err(Refusal::Unavailable)
    }

    fn snapshot(
        &self,
        mut state: MutexGuard<'_, State>,
        outbox: &Outbox,
        messages: Vec<saved::ShownRow>,
        saved: &SavedSession,
    ) -> Result<(Box<RawValue>, Option<Arc<Close>>), Refusal> {
        let subscription = if let Some(watcher) = state.watcher(outbox) {
            watcher.subscription.clone()
        } else {
            let subscription = SubscriptionId::from(random_hex());
            outbox.subscribe(&self.about.id);
            state.watchers.push(Watcher {
                subscription: subscription.clone(),
                outbox: outbox.clone(),
            });
            subscription
        };
        let route = self.about.route.as_ref().ok();
        let model = route.map(|route| route.model.as_str());
        let model = model.or(match &self.about.request {
            Request::FromFile { model, .. } => model.as_deref(),
            Request::Known(_) => None,
        });
        let usage = if state.usage.has_answers() {
            StatusBar::from(&self.usage(&state))
        } else {
            usage::saved(saved)
        };
        let answer = to_raw_value(&Snapshot {
            session_id: &self.about.id,
            stored_session_id: &self.about.id,
            subscription_id: subscription,
            message_count: messages.len(),
            messages,
            running: state.running.is_some(),
            authority_epoch: wire::AUTHORITY_EPOCH,
            replay_epoch: &self.replay_epoch,
            last_sequence: state.sequence,
            revision: state.revision,
            execution_generation: state.generation,
            pending: self.pending(&state),
            prompts: [],
            info: SnapshotInfo {
                model,
                provider: route.map(|route| route.provider.as_str()),
                source: &self.about.source,
                profile_id: &self.about.gateway.profile_id,
                profile_name: &self.about.gateway.profile_name,
                desktop_protocol: wire::PROTOCOL,
                cwd: self.about.cwd.as_deref(),
                started_at: state.part.started_at,
                usage,
            },
        })?;
        Ok((answer, state.close.take()))
    }

    /// Checks that a client which asks for this chat again asks for the same.
    pub(super) fn check_request(&self, request: &Map<String, Value>) -> Result<(), Refusal> {
        let changed: BTreeSet<_> = match &self.about.request {
            Request::Known(first) => {
                let names = first.keys().chain(request.keys());
                let is_changed = |name: &&String| first.get(*name) != request.get(*name);
                names.filter(is_changed).map(String::as_str).collect()
            }
            Request::FromFile { source, model, cwd } => {
                let has = |name| request.get(name).and_then(Value::as_str);
                // The file has one folder: the one for the row, if the client named one.
                let folder = if has("row_cwd").is_some() {
                    "row_cwd"
                } else {
                    "cwd"
                };
                let wants = has(folder).map(|folder| Some(folder).filter(|name| !name.is_empty()));
                [
                    ("source", has("source") != Some(source)),
                    (
                        "model",
                        has("model").is_some_and(|name| Some(name) != model.as_deref()),
                    ),
                    (folder, wants.is_some_and(|folder| folder != cwd.as_deref())),
                ]
                .into_iter()
                .filter_map(|(name, is_changed)| is_changed.then_some(name))
                .collect()
            }
        };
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
        let is_its_own =
            |watcher: &Watcher| watcher.subscription == *subscription && watcher.outbox.is(outbox);
        let before = state.watchers.len();
        state.watchers.retain(|watcher| !is_its_own(watcher));
        let has_left = state.watchers.len() < before;
        if has_left {
            outbox.unsubscribe(&self.about.id);
        }
        has_left
    }

    /// The connection has ended.
    ///
    /// Nobody can come back for the answer to a single question from the command line, so its turn stops when
    /// the last client is gone. A client that lost its subscription before, because it did not read, is not
    /// one of them: then the turn goes on, as in Hermes.
    pub(super) fn forget(&self, outbox: &Outbox) {
        let mut state = self.state();
        let before = state.watchers.len();
        state.watchers.retain(|watcher| !watcher.outbox.is(outbox));
        if state.watchers.is_empty()
            && before > 0
            && self.about.source == "oneshot"
            && let Some(running) = &mut state.running
        {
            running.stop(&self.halt);
            tracing::info!(
                target: "gateway.session_controls",
                "client_gone session={} source=oneshot action=interrupt",
                self.about.id
            );
        }
    }

    /// Accepts a message. The same message a second time gives the same receipt.
    ///
    /// The caller sends the receipt to the client, and then runs [`Session::work`].
    pub(super) async fn submit(&self, outbox: &Outbox, message: NewMessage) -> Answer {
        if !self.is_watched_by(outbox) {
            return Err(Refusal::NotWatching);
        }
        // Hermes checks this gate before the write. A stop that begins during the write still queues the
        // message; the claim then pauses it, and no turn starts. A restart wait has not cancelled this token.
        if self.drain.is_cancelled() {
            return Err(Refusal::Draining);
        }
        let (id, part) = (self.about.saved_id.clone(), self.part());
        let check = self
            .storage
            .write(move |store| store.check_session(&id, &part));
        check.await.map_err(|problem| match problem {
            // The chat is there, but its newest part is away.
            StorageError::Store(StoreError::NoSession(id)) if id != self.about.saved_id => {
                Refusal::Unavailable
            }
            problem => problem.into(),
        })?;
        let mut state = self.state();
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
        // The lines of the log about a turn have the name of the chat, see `logging`.
        let span = tracing::error_span!("turn", chat = %self.about.id);
        while let Some(started) = self.start_turn().instrument(span.clone()).await {
            let turn = async {
                let stop = match started {
                    Ok(cancel) => {
                        let prepared = self.prepare().await;
                        self.save_question().await;
                        match prepared {
                            _ if cancel.is_cancelled() => {
                                log_the_interrupt();
                                self.interrupted()
                            }
                            Ok(route) => self.ask(&llm, route, &cancel).await,
                            Err(problem) => Stop::NoRoute(problem),
                        }
                    }
                    Err(NoHistory) => Stop::NoHistory,
                };
                self.end_turn(stop).await;
            };
            turn.instrument(span.clone()).await;
        }
        self.finish_close().await;
    }

    /// The end of a turn that somebody stopped.
    fn interrupted(&self) -> Stop {
        if let Some(running) = &mut self.state().running
            && !running.is_stopped
        {
            running.stop_notice = self.halt.notice();
        }
        Stop::Interrupted
    }

    /// Stops the running turn.
    pub(super) fn interrupt(&self, generation: Generation) -> Answer {
        let mut state = self.state();
        if state.generation != generation {
            return Err(Refusal::StaleGeneration);
        }
        if let Some(running) = &mut state.running {
            running.stop(&self.halt);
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
        let ended = match &state.admissions[place].progress {
            Progress::Ended(_, ended) if with_result => Some(ended),
            _ => None,
        };
        Ok(to_raw_value(&ReceiptWithResult {
            receipt: self.receipt(&state, place),
            result: ended.map(|ended| self.result(ended)).transpose()?,
            usage: ended.map(|ended| usage_of(ended)).transpose()?,
        })?)
    }

    pub(super) fn stats(&self) -> Answer {
        Ok(to_raw_value(
            &self.state().usage.stats(self.about.route.as_ref().ok()),
        )?)
    }

    /// Hermes logs the claim gate, including its line, and leaves the message queued.
    fn paused_for_drain(&self, state: &mut State, queued: bool) -> bool {
        if !queued || !self.drain.is_cancelled() {
            return false;
        }
        let chat = &self.about.id;
        tracing::warn!(
            target: "gateway.session_authority",
            parent: None,
            "Session {chat} paused: runtime_draining at _require_admission_open:338"
        );
        state.has_worker = false;
        true
    }

    /// Takes the oldest waiting message. Returns its place. The message before it is settled.
    fn take_message(&self) -> Option<usize> {
        let mut state = self.state();
        state.is_claimed = false;
        let waits = |admission: &Admission| matches!(admission.progress, Progress::Queued);
        let place = state.admissions.iter().position(waits);
        if self.paused_for_drain(&mut state, place.is_some()) {
            return None;
        }
        state.has_worker = place.is_some();
        state.is_claimed = place.is_some();
        place
    }

    /// Starts the turn of the oldest waiting message. Returns the way to stop it.
    async fn start_turn(&self) -> Option<Result<CancellationToken, NoHistory>> {
        let place = self.take_message()?;
        let Some(generation) = self.claim_turn().await else {
            let mut state = self.state();
            state.has_worker = false;
            state.is_claimed = false;
            return None;
        };
        self.does(|| "starting new turn".to_owned());
        let id = self.part();
        let history = self.storage.read(move |reader| {
            let messages = reader.active_messages(&id)?;
            messages.ok_or(StoreError::NoSession(id))
        });
        let history = history.await;
        let mut state = self.state();
        state.generation = generation.into();
        state.admissions[place].progress = Progress::Started(state.generation);
        // Hermes removes the space around each message.
        let message = &state.admissions[place].message;
        let stored = message.text.readable().trim();
        let api = message
            .text_for_model
            .as_ref()
            .map(|text| text.readable().trim().to_owned());
        let asked = Message::asked(stored, api.as_deref());
        let length = message.text.readable().trim().chars().count();
        let (history, problem) = match history {
            Ok(history) => (history, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        let last_row = history
            .last()
            .and_then(|last| last.id.sqlite_id())
            .map_or(0, MessageId::get);
        let history = saved::for_model(&history);
        // As in Hermes, the longer chat counts. Another program can add messages to the one in the file.
        let kept = state.kept.take_if(|_| problem.is_none());
        let kept = kept.filter(|kept| kept.len() > history.len());
        let history = kept.unwrap_or(history);
        // A summary is not an unanswered question. The next question still gets its own receipt.
        let is_in_older_question = history
            .last()
            .is_some_and(|last| last.role == Role::User && !last.is_summary);
        let mut turn = Turn::new(history.clone(), asked, mem::take(&mut state.health));
        if state.needs_break {
            turn.set_needs_break();
        }
        tracing::info!(
            target: "gateway.run",
            parent: None,
            "inbound message: platform=local chat={} msg_len={length}",
            self.about.id,
        );
        if let Some(problem) = &problem {
            tracing::error!(
                target: "gateway.session",
                parent: None,
                "Transcript read failed for session {}; refusing to treat the conversation as empty: {problem}",
                self.about.id
            );
        } else if let Ok(Route {
            provider, model, ..
        }) = &self.about.route
        {
            tracing::info!(
                target: "agent.turn_context",
                "conversation turn: session={} model={model} provider={provider} platform=cli history={}",
                self.about.id,
                turn.history()
            );
        }
        state.usage.start_turn();
        self.publish(
            &mut state,
            Some(place),
            "message.start",
            &TurnStart { turn_id: turn.id() },
        );
        let cancel = self.halt.token.child_token();
        state.running = Some(Running {
            admission: place,
            question: None,
            question_uid: MessageUid::random(),
            last_row,
            is_in_older_question,
            history,
            note: None,
            system: None,
            tools: Arc::default(),
            turn,
            cancel: cancel.clone(),
            is_stopped: false,
            stop_notice: None,
            began: Instant::now(),
            heard: tokio::time::Instant::now(),
        });
        self.turns_changed.notify_one();
        self.publish_queue(&mut state, Some(place));
        Some(problem.map_or(Ok(cancel), |_| Err(NoHistory)))
    }

    /// Writes the start of a turn into the file, and returns its number. Waits while the file does not take it, until
    /// the gateway stops. The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn claim_turn(&self) -> Option<i64> {
        let (chat, mut has_warned) = (&self.about.id, false);
        let (mut last, mut last_of_full_disk) = (Duration::ZERO, Duration::ZERO);
        loop {
            let (id, part) = (self.about.saved_id.clone(), self.part());
            let start = move |store: &mut Store| store.start_turn(&id, &part);
            let problem = match self.storage.write(start).await {
                Ok(generation) => return Some(generation),
                Err(problem) => problem,
            };
            let Some(error) = problem.repr().filter(|_| problem.can_pass()) else {
                tracing::warn!(target: "gateway.session_authority", parent: None, "Session {chat} paused: {problem}");
                return None;
            };
            if self.drain.is_cancelled() {
                return None;
            }
            let pause = if problem.is_disk_full() {
                let pause = longer(&mut last_of_full_disk, &PAUSES_OF_FULL_DISK);
                if mem::replace(&mut has_warned, true) {
                    tracing::debug!(
                        target: "gateway.session_authority",
                        parent: None,
                        "Session {chat} still waiting on a full disk; retrying in {:.1}s",
                        pause.as_secs_f64()
                    );
                } else {
                    tracing::warn!(
                        target: "gateway.session_authority",
                        parent: None,
                        "Session {chat} cannot start a turn: the state volume is full; retrying in {:.1}s (backing \
                         off to {:.0}s)",
                        pause.as_secs_f64(),
                        PAUSES_OF_FULL_DISK.end().as_secs_f64()
                    );
                }
                pause
            } else {
                let pause = longer(&mut last, &PAUSES_AT_THE_START);
                tracing::warn!(
                    target: "gateway.session_authority",
                    parent: None,
                    "Session {chat} claim deferred by storage ({error}); retrying in {:.1}s",
                    pause.as_secs_f64()
                );
                pause
            };
            // Hermes does not count the pause.
            self.state().is_claimed = false;
            tokio::time::timeout(pause, self.drain.cancelled())
                .await
                .ok();
            // Under the lock: a stop cancels first and looks at the claims then, so it sees this one or ends it.
            let mut state = self.state();
            if self.paused_for_drain(&mut state, true) {
                return None;
            }
            state.is_claimed = true;
        }
    }

    /// Saves the question before the model gets it.
    async fn save_question(&self) {
        let text = self.text_of_question();
        let Some(question) = self.question(&text) else {
            return;
        };
        let id = self.part();
        let saved = self
            .storage
            .write(move |store| store.append(&id, &question.message));
        match saved.await {
            Ok(row) => {
                let mut state = self.state();
                if let Some(running) = &mut state.running {
                    running.question = Some((row, text.into()));
                }
            }
            // The end of the turn tries again.
            Err(problem) => log_unsaved(&problem),
        }
    }

    fn text_of_question(&self) -> String {
        let state = self.state();
        let running = state.running.as_ref();
        running.map_or_else(String::new, |running| {
            state.admissions[running.admission]
                .message
                .text
                .readable()
                .to_owned()
        })
    }

    /// The question of the running turn for the file, with this text.
    fn question(&self, text: &str) -> Option<BatchMessage> {
        let state = self.state();
        let running = state.running.as_ref()?;
        let Admission { id, message, .. } = &state.admissions[running.admission];
        let for_model = message.text_for_model.as_ref().map(WireText::readable);
        let with_note = running.note.as_ref().map(|note| {
            let text = for_model.unwrap_or(text).trim();
            format!("{text}\n\n{note}")
        });
        let for_model = with_note.as_deref().or(for_model);
        let submission = &message.submission_id;
        let mut question = saved::question(&self.about.id, id, submission, text, for_model);
        question.message.uid = Some(running.question_uid.clone());
        Some(question)
    }

    /// Asks the model until the answer is complete, and asks again after a problem that can pass.
    async fn ask(
        self: &Arc<Self>,
        llm: &LlmClient,
        route: &Route,
        cancel: &CancellationToken,
    ) -> Stop {
        let mut now = Step::Ask;
        let mut tools = None;
        loop {
            let next = if now == Step::RunTools {
                self.run_tools(&mut tools, route, cancel).await
            } else {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => {
                        log_the_interrupt();
                        return self.interrupted();
                    }
                    next = self.step(now, llm, route) => next,
                }
            };
            self.show_notices();
            now = match next {
                ControlFlow::Continue(step) => step,
                ControlFlow::Break(stop) => {
                    if matches!(stop, Stop::Refused(_)) {
                        // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                        self.tell(
                            "⚠️ The model declined to respond to this request (safety refusal).",
                        );
                    }
                    return stop;
                }
            };
        }
    }

    /// Does what the turn needs next from the model server.
    async fn step(&self, now: Step, llm: &LlmClient, route: &Route) -> ControlFlow<Stop, Step> {
        match now {
            Step::Ask | Step::RunTools if self.gets_no_stream() => {
                self.ask_for_the_whole_answer(llm, route).await
            }
            Step::Ask | Step::RunTools => self.ask_once(llm, route).await,
            Step::AskForTheWholeAnswer => self.ask_for_the_whole_answer(llm, route).await,
            Step::Pause(pause) => {
                self.pause(pause).await;
                self.of_turn(|turn| turn.after_pause(route))
            }
            Step::CheckNetwork | Step::GoOnInLine => {
                let address = llm.first_address(route);
                let is_reachable = now == Step::GoOnInLine || network::is_reachable(&address).await;
                let place = || llm.network().place_in_line(&address);
                self.of_turn(|turn| {
                    turn.network_is(is_reachable, &address, place, route, Instant::now())
                })
            }
        }
    }

    /// Runs the tools that the model called. The calls are in the file before the first tool starts, and each result is
    /// there before the model gets it.
    ///
    /// Hermes: `run_tool_round` in `agent/turn_tool_round.py`.
    async fn run_tools(
        self: &Arc<Self>,
        tools: &mut Option<ToolTurn>,
        route: &Route,
        cancel: &CancellationToken,
    ) -> ControlFlow<Stop, Step> {
        if let Err(problem) = self.save_parts().await {
            log_unsaved(&problem);
            return ControlFlow::Break(Stop::Unsaved {
                cause: problem.cause(),
                response: String::new(),
            });
        }
        let tools = match tools {
            Some(tools) => tools,
            None => match self.tools_for(route).await {
                Ok(new) => tools.insert(new),
                Err(problem) => return ControlFlow::Break(Stop::NoRoute(problem)),
            },
        };
        let taken = self.with_turn(|turn| {
            let before = ChatBefore {
                call_ids: turn.call_ids(),
                ends_with_result: turn.ends_with_result(),
            };
            Some((turn.take_round()?, before))
        });
        let Some((mut round, before)) = taken.flatten() else {
            return ControlFlow::Break(self.interrupted());
        };
        if let Some(agent) = &self.about.agent {
            round.text = without_keys(agent, vec![round.text]).await.concat();
        }
        let (interrupt, events) = (tools.interrupt(), tools.events());
        let on_saved = |answer: &NewRow| self.show_text_beside_calls(answer);
        let verdict = {
            let run = tools.run(round, before, &on_saved);
            tokio::pin!(run);
            let mut is_told = false;
            let mut signs = tokio::time::interval(SIGN_OF_LIFE);
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled(), if !is_told => {
                        is_told = true;
                        log_the_interrupt();
                        interrupt.stop(Some(self.halt.reason()));
                    }
                    verdict = &mut run => break verdict,
                    _ = signs.tick() => {
                        if let Some(running) = &mut self.state().running {
                            running.heard = tokio::time::Instant::now();
                        }
                        if let Some(doing) = events.doing() {
                            self.does(|| doing);
                        }
                    }
                }
            }
        };
        let rows = tools.take_rows();
        let lines = tools.take_lines();
        self.with_turn(|turn| {
            turn.add_round(rows.into_iter().filter_map(saved::of_tools).collect());
            turn.say(lines);
        });
        self.show_notices();
        let cause = verdict
            .save_error
            .map_or("unknown", |error| StorageError::Store(error).cause());
        let next = match verdict.end {
            ToolRoundEnd::Continue => {
                let calls = self.with_turn(|turn| {
                    turn.end_round();
                    turn.calls()
                });
                if let Some(calls) = calls {
                    self.does(|| format!("tool results posted, continuing iteration #{calls}"));
                }
                Step::Ask
            }
            ToolRoundEnd::Retry => Step::Ask,
            ToolRoundEnd::GuardrailHalt {
                decision,
                final_response,
            } => {
                // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                self.tell(&format!(
                    "⚠️ Tool guardrail halted {}: {}",
                    decision.tool_name, decision.code
                ));
                self.print(&format!("\n{final_response}\n"));
                let text = final_response.clone();
                self.change_text(|turn| Some(turn.count(text)));
                self.close_text();
                return ControlFlow::Break(Stop::Halted(final_response));
            }
            ToolRoundEnd::PartialExit {
                final_response,
                failure_reason,
            } => {
                return ControlFlow::Break(Stop::WrongCalls {
                    response: final_response,
                    reason: failure_reason,
                });
            }
            ToolRoundEnd::NotSaved { .. } => {
                return ControlFlow::Break(Stop::Unsaved {
                    cause,
                    response: String::new(),
                });
            }
        };
        if cancel.is_cancelled() {
            return ControlFlow::Break(self.interrupted());
        }
        ControlFlow::Continue(next)
    }

    /// Prepares the tools for the running turn.
    async fn tools_for(self: &Arc<Self>, route: &Route) -> Result<ToolTurn, String> {
        let agent = self.about.agent.clone();
        let agent = agent.ok_or("the chat has no tools")?;
        let facts = {
            let state = self.state();
            let running = state.running.as_ref().ok_or("no turn runs")?;
            ForTurn {
                part: state.part.id.clone(),
                turn: running.turn.id().to_owned(),
                model: route.model.clone(),
                provider: route.provider.clone(),
                context_length: route.context_length,
                tools: Arc::clone(&running.tools),
                file: Arc::clone(&self.storage) as _,
            }
        };
        let session = Arc::clone(self);
        let tools = spawn_blocking(move || agent.tools_for(session, facts)).await;
        tools.map_err(|problem| problem.to_string())
    }

    /// Changes the running turn. `None` if no turn runs.
    fn with_turn<T>(&self, change: impl FnOnce(&mut Turn) -> T) -> Option<T> {
        let mut state = self.state();
        let running = state.running.as_mut()?;
        Some(change(&mut running.turn))
    }

    /// Shows the text that the model wrote beside its calls as a whole. The file has it now.
    fn show_text_beside_calls(&self, answer: &NewRow) {
        let SavedMessage::Assistant(answer) = &answer.body else {
            return;
        };
        let text = saved::text_of(&answer.content);
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return;
        };
        if let Some(already_streamed) = running.turn.interim(&text) {
            let whole = WholeText {
                text: &text,
                already_streamed,
                turn_id: running.turn.id(),
                segment: running.turn.segment(),
            };
            let place = Some(running.admission);
            self.publish(&mut state, place, "message.interim", &whole);
            running.turn.end_segment();
        }
        state.running = Some(running);
        drop(state);
        self.close_text();
    }

    /// Tells the clients that no more text comes before the tools.
    fn close_text(&self) {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return;
        };
        let place = Some(running.admission);
        if running.turn.close_text() {
            self.publish(&mut state, place, "message.delta", &TextEnd { text: () });
        }
    }

    /// Sends an event about a tool of the running turn.
    pub(super) fn tell_of_tool(&self, kind: &'static str, payload: &impl Serialize) {
        let mut state = self.state();
        let place = state.running.as_mut().map(|running| {
            running.heard = tokio::time::Instant::now();
            running.admission
        });
        self.publish(&mut state, place, kind, payload);
    }

    /// Prints a text for the person as it is.
    pub(super) fn print(&self, text: &str) {
        let mut state = self.state();
        let place = state.running.as_ref().map(|running| running.admission);
        self.publish(&mut state, place, "agent.print", &Printed { text });
    }

    /// Gets the start of all requests of this turn, and saves what the file does not have of it.
    async fn prepare(&self) -> Result<&Route, String> {
        let route = self.about.route.as_ref().map_err(String::clone)?;
        let Some(agent) = &self.about.agent else {
            return Ok(route);
        };
        let (part, history) = {
            let state = self.state();
            let Some(running) = &state.running else {
                return Ok(route);
            };
            (state.part.clone(), running.history.clone())
        };
        let saved = if agent.needs_saved_head(&part.id) {
            self.saved_head(part.id.clone()).await
        } else {
            SavedHead::default()
        };
        let id = part.id.clone();
        let (model, provider) = (route.model.clone(), route.provider.clone());
        let (context_length, agent_of_task) = (route.context_length, Arc::clone(agent));
        let head = move || {
            let questions = history.iter().filter(|message| message.role == Role::User);
            agent_of_task.head(Before {
                part: part.id,
                started_at: part.started_at,
                model: &model,
                provider: &provider,
                context_length,
                questions: questions.map(|message| &*message.content).collect(),
                has_history: !history.is_empty(),
                saved,
            })
        };
        let head = tokio::task::spawn_blocking(head).await;
        let head = head.map_err(|problem| problem.to_string())?;
        if let Some(running) = &mut self.state().running {
            running.system = Some(head.system);
            running.tools = head.tools;
            if let Some(note) = &head.note {
                running.turn.add_note(note);
            }
            running.note = head.note;
        }
        self.save_head(agent, id, head.to_save).await;
        Ok(route)
    }

    /// The start of the requests as the file has it. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn saved_head(&self, part: SavedId) -> SavedHead {
        let id = part.clone();
        let read = self.storage.read(move |reader| {
            let chat = reader.session(&id)?;
            let pin = reader.tool_pin(&id)?;
            Ok((chat, pin))
        });
        let (chat, pin) = match read.await {
            Ok(saved) => saved,
            Err(problem) => {
                tracing::warn!(
                    target: "agent.conversation_loop",
                    "Session DB get_session failed for {part}: {problem}. Falling back to a fresh system prompt."
                );
                return SavedHead::default();
            }
        };
        let config = chat.as_ref().map(|chat| &chat.model_config);
        let epoch = match config {
            Some(ModelConfig::Known(config)) => config
                .get(SESSION_EPOCH_KEY)
                .and_then(|epoch| epoch.to_string().parse().ok()),
            _ => None,
        };
        SavedHead {
            prompt: chat.and_then(|chat| chat.details.system_prompt),
            pin,
            epoch: epoch.unwrap_or_default(),
        }
    }

    /// The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn save_head(&self, agent: &ChatAgent, part: SavedId, head: ToSave) {
        if head.prompt.is_none() && head.pin.is_none() {
            return;
        }
        let id = part.clone();
        let save = move |store: &mut Store| {
            if let Some(prompt) = &head.prompt {
                store.set_system_prompt(&id, prompt)?;
            }
            match &head.pin {
                Some(pin) => store.set_tool_pin(&id, pin),
                None => Ok(()),
            }
        };
        match self.storage.write(save).await {
            Ok(()) => agent.is_saved(&part),
            Err(problem) => tracing::warn!(
                target: "agent.conversation_loop",
                "Session DB update_system_prompt failed for session {part}: {problem}. Subsequent turns will rebuild the \
                 system prompt and miss the prefix cache."
            ),
        }
    }

    /// Waits. As in Hermes, a turn that waits is not one that hangs, so a restart waits for it too.
    async fn pause(&self, pause: Duration) {
        let mut left = pause;
        while !left.is_zero() {
            let part = left.min(SIGN_OF_LIFE);
            tokio::time::sleep(part).await;
            left -= part;
            if let Some(running) = &mut self.state().running {
                running.heard = tokio::time::Instant::now();
            }
        }
    }

    /// Sends one request that wants a stream.
    async fn ask_once(&self, llm: &LlmClient, route: &Route) -> ControlFlow<Stop, Step> {
        let Some(mut question) = self.next_question() else {
            return ControlFlow::Break(Stop::Interrupted);
        };
        let on_part = |part: AnswerPart<'_>| self.add_part(part);
        let mut refusals = 0;
        loop {
            let at = Instant::now();
            let body = to_body(&question, route)?;
            let size = body.len();
            let answered = llm.answer(route, body, on_part).await;
            if self.changes_thinking(&answered, &mut question, &mut refusals, route) {
                continue;
            }
            let knows_usage = question.form == AnswerForm::Stream { with_usage: true };
            if knows_usage && answered.as_ref().is_err_and(LlmError::rejects_usage) {
                self.state().server_counts_no_tokens = true;
                question.form = AnswerForm::Stream { with_usage: false };
                continue;
            }
            self.save_anchor(&answered, route).await;
            return self.add_answer(answered, &Sent { route, at, size });
        }
    }

    /// Whether the model server refused what the request says about thoughts. Then the request says what this server
    /// takes, and the later requests of the chat say it too.
    ///
    /// Hermes: `_recover_reasoning_rejection` in `agent/turn_recovery.py`.
    fn changes_thinking(
        &self,
        answered: &Result<Answered, LlmError>,
        question: &mut Question,
        refusals: &mut u32,
        route: &Route,
    ) -> bool {
        const MOST_REFUSALS: u32 = 2;
        let Err(problem) = answered else {
            return false;
        };
        let can_change = *refusals < MOST_REFUSALS && question.thinking != Thinking::Unsaid;
        let Some(problem) = problem.refused_thinking().filter(|_| can_change) else {
            return false;
        };
        *refusals += 1;
        let line = {
            let thoughts = &mut self.state().thoughts;
            let usual = thoughts.allowed.as_ref().unwrap_or(&route.thinking);
            if question.thinking == Thinking::Off && *usual != Thinking::Off {
                question.thinking = usual.clone();
                thoughts.are_needed = true;
                *refusals = MOST_REFUSALS;
                None
            } else {
                let (next, line) = question.thinking.after_refusal(problem, &route.model);
                question.thinking = next.clone();
                thoughts.allowed = Some(next);
                line
            }
        };
        if let Some(line) = line {
            self.tell(&line);
        }
        true
    }

    fn gets_no_stream(&self) -> bool {
        let state = self.state();
        let running = state.running.as_ref();
        running.is_some_and(|running| running.turn.takes_no_stream())
    }

    /// Sends one request that wants no stream. Clients see its text at once only if they wait for a stream.
    async fn ask_for_the_whole_answer(
        &self,
        llm: &LlmClient,
        route: &Route,
    ) -> ControlFlow<Stop, Step> {
        let Some(mut question) = self.next_question() else {
            return ControlFlow::Break(Stop::Interrupted);
        };
        question.form = AnswerForm::Whole;
        let on_text = |text: &str| {
            if !self.gets_no_stream() {
                self.add_part(AnswerPart::Text(text));
            }
        };
        let mut refusals = 0;
        let answered = loop {
            let body = to_body(&question, route)?;
            let answered = llm.whole_answer(route, body, on_text).await;
            if !self.changes_thinking(&answered, &mut question, &mut refusals, route) {
                break answered;
            }
        };
        self.save_anchor(&answered, route).await;
        self.end_text(&answered);
        self.of_turn(|turn| turn.add_whole_answer(answered, route, Instant::now()))
    }

    /// Changes the running turn. A turn that somebody stopped has no next step.
    fn of_turn(
        &self,
        change: impl FnOnce(&mut Turn) -> ControlFlow<Stop, Step>,
    ) -> ControlFlow<Stop, Step> {
        let next = self.with_turn(change);
        next.unwrap_or(ControlFlow::Break(Stop::Interrupted))
    }

    /// Starts a request of the running turn.
    fn next_question(&self) -> Option<Question> {
        self.change_text(Turn::end_filter);
        let mut state = self.state();
        let with_usage = !state.server_counts_no_tokens;
        let is_off_once = state.running.as_mut()?.turn.wants_no_thoughts();
        let route = self.about.route.as_ref().ok();
        let thinking = state.thoughts.for_request(route, is_off_once);
        let running = state.running.as_mut()?;
        let now = Instant::now();
        running.heard = tokio::time::Instant::now();
        let calls = running.turn.calls();
        let (messages, max_tokens) = running.turn.ask(now);
        let (system, tools) = (running.system.clone(), Arc::clone(&running.tools));
        let (place, iteration) = (running.admission, running.turn.calls());
        if iteration > calls {
            self.publish(
                &mut state,
                Some(place),
                "agent.step",
                &StepStart { iteration },
            );
            if calls > 0 {
                self.publish_usage(&mut state, place);
            }
        }
        drop(state);
        self.does(|| format!("starting API call #{iteration}"));
        self.show_notices();
        Some(Question {
            system,
            messages: tool_calls::repair(messages),
            tools,
            max_tokens,
            thinking,
            form: AnswerForm::Stream { with_usage },
        })
    }

    fn add_part(&self, part: AnswerPart<'_>) {
        self.does(|| "receiving stream response".to_owned());
        self.change_text(|turn| match part {
            AnswerPart::Text(text) => turn.add_text(text),
            AnswerPart::Thoughts => {
                turn.hide_face();
                None
            }
            AnswerPart::Call(name) => {
                turn.begin_call(name);
                None
            }
            AnswerPart::Other => None,
        });
        if let AnswerPart::Call(name) = part {
            self.tell_of_tool("tool.generating", &CallBegins { name });
        }
    }

    /// Sends the text that `change` returns, and the length of the text before it.
    fn change_text(&self, change: impl FnOnce(&mut Turn) -> Option<(String, usize)>) {
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return;
        };
        running.heard = tokio::time::Instant::now();
        let new = change(&mut running.turn);
        self.publish_notices(&mut state, &mut running);
        if let Some((text, offset)) = new {
            let delta = TextDelta {
                text: &text,
                turn_id: running.turn.id(),
                segment: running.turn.segment(),
                offset,
            };
            let message = Some(running.admission);
            let has_client = self.publish(&mut state, message, "message.delta", &delta);
            // `hermes -z` and `hermes chat -q` show only the whole answer at the end.
            let options = &state.admissions[running.admission].message.options;
            if has_client && options.is_finite != Some(true) {
                running.turn.was_seen(&text);
            }
        }
        state.running = Some(running);
    }

    fn add_answer(
        &self,
        answered: Result<Answered, LlmError>,
        sent: &Sent<'_>,
    ) -> ControlFlow<Stop, Step> {
        self.end_text(&answered);
        self.of_turn(|turn| turn.add_answer(answered, sent, Instant::now()))
    }

    /// Ends the text of a request, and counts the tokens of an answer that is complete.
    fn end_text(&self, answered: &Result<Answered, LlmError>) {
        self.change_text(|turn| turn.end_text(answered));
        let mut state = self.state();
        let waited = state
            .running
            .as_ref()
            .map(|running| running.turn.waited(Instant::now()));
        if let Ok(answer) = answered
            && answer.ending == Ending::Finished
            && let Some(waited) = waited
        {
            state.usage.add(answer.usage, waited);
        }
    }

    /// Shows what the running turn has to say.
    fn show_notices(&self) {
        let mut state = self.state();
        if let Some(mut running) = state.running.take() {
            self.publish_notices(&mut state, &mut running);
            state.running = Some(running);
        }
    }

    fn publish_notices(&self, state: &mut State, running: &mut Running) {
        let place = Some(running.admission);
        for notice in running.turn.take_notices() {
            match notice {
                Notice::Line(text) => self.publish_line(state, place, &text),
                Notice::Now(text) => {
                    self.publish(state, place, "thinking.delta", &Now { text: &text });
                }
                Notice::Print(text) => {
                    self.publish(state, place, "agent.print", &Printed { text: &text });
                }
                Notice::Text(text) => {
                    let (text, offset) = running.turn.count(text);
                    let delta = TextDelta {
                        text: &text,
                        turn_id: running.turn.id(),
                        segment: running.turn.segment(),
                        offset,
                    };
                    self.publish(state, place, "message.delta", &delta);
                }
            }
        }
    }

    /// Shows a line about the running turn, for example why it waits.
    fn tell(&self, text: &str) {
        let mut state = self.state();
        let place = state.running.as_ref().map(|running| running.admission);
        self.publish_line(&mut state, place, text);
    }

    fn publish_line(&self, state: &mut State, place: Option<usize>, text: &str) {
        let line = Line {
            kind: "lifecycle",
            text,
        };
        self.publish(state, place, "status.update", &line);
    }

    /// Saves how the turn ended, and tells the watchers.
    async fn end_turn(&self, stop: Stop) {
        let (mut end, history, is_in_older_question, stop_notice) = {
            let mut state = self.state();
            let Some(mut running) = state.running.take() else {
                return;
            };
            if matches!(stop, Stop::Interrupted) && running.turn.is_asking() {
                running.turn.end_line();
            }
            self.publish_notices(&mut state, &mut running);
            let route = self.about.route.as_ref().ok();
            let (end, health) = running.turn.end(stop, route, Instant::now());
            state.health = health;
            state.needs_break = running.turn.needs_break();
            let history = running.turn.history();
            let is_in_older_question = running.is_in_older_question;
            // A turn that waited for the next try has another end in Hermes, without this notice.
            let stop_notice = running
                .stop_notice
                .filter(|_| end.outcome == Outcome::Interrupted && end.exit_reason.is_some());
            // The turn runs until its end is in the file.
            state.running = Some(running);
            (end, history, is_in_older_question, stop_notice)
        };
        let mut saved = if end.has_run {
            self.save_end(&mut end).await
        } else {
            Saved::default()
        };
        self.save_usage(&end).await;
        if end.has_run {
            self.save_runtime().await;
            self.save_route().await;
        }
        self.does_nothing().await;
        if is_in_older_question {
            saved.turn = None;
        }
        let Some(settlement) = self.settlement(stop_notice) else {
            return;
        };
        let settled = self.settle(&settlement).await;
        let is_full = settled.as_ref().is_err_and(StorageError::is_disk_full);
        let storage_warning = is_full.then(|| self.explain_full_disk(&settlement, &saved));
        let unsaved_warning = match saved.problem {
            Some(cause) => Some(self.warn_unsaved(cause).await),
            None => None,
        };
        let (kept, is_hidden) = (end.kept, saved.is_hidden);
        let warning = storage_warning
            .clone()
            .or(unsaved_warning)
            .or_else(|| stop_notice.map(str::to_owned));
        let place = self.announce_end(
            end,
            saved,
            history,
            (storage_warning, warning),
            settled.ok(),
            is_in_older_question,
        );
        let Some(place) = place else {
            return;
        };
        if is_hidden {
            // As in Hermes, the numbers of the chat come from the file again until the next answer.
            self.state().usage = ChatUsage::default();
        }
        if is_full {
            // The person sees the end now. The next turn waits for the file.
            self.publish_queue(&mut self.state(), Some(place));
            if !self.settle_when_there_is_space(&settlement).await {
                return;
            }
        }
        if kept == Kept::Nothing {
            self.start_new().await;
        }
        if !is_full {
            self.publish_queue(&mut self.state(), Some(place));
        }
    }

    /// Gives the chat its next part, which has no messages. The old part keeps its own. The log line is from Hermes
    /// (MIT, see test-kit/HERMES-LICENSE).
    async fn start_new(&self) {
        let (id, part) = (self.about.saved_id.clone(), self.part());
        tracing::info!(target: "gateway.run", "Auto-resetting session {part} after compression exhaustion.");
        let digits: String = random_hex().chars().take(8).collect();
        let name = format!("{}_{digits}", Local::now().format("%Y%m%d_%H%M%S"));
        let Ok(next) = SavedId::new(name) else {
            return;
        };
        let started_at = Timestamp::now();
        let next_id = next.clone();
        let next = NextPart {
            id: next,
            source: self.about.source.clone(),
            cwd: self.about.cwd.clone(),
            model: self
                .about
                .route
                .as_ref()
                .ok()
                .map(|route| route.model.clone()),
            started_at,
        };
        let reset = move |store: &mut Store| store.reset_local_session(&id, &part, &next);
        match self.storage.write(reset).await {
            Ok((generation, revision)) => {
                let mut state = self.state();
                state.generation = generation.into();
                state.revision = revision.into();
                state.part = Part {
                    id: next_id,
                    started_at: started_at.as_secs_f64(),
                };
                state.kept = None;
                state.usage = ChatUsage::default();
                state.server_counts_no_tokens = false;
                state.needs_break = false;
                state.thoughts = Thoughts::default();
            }
            // The next message is too large again, and then the gateway tries again.
            Err(problem) => {
                tracing::error!(target: "gateway.run", "Auto-resetting session failed: {problem}");
            }
        }
    }

    fn part(&self) -> SavedId {
        self.state().part.id.clone()
    }

    /// Writes the messages of the turn that the file does not have into it.
    async fn save_end(&self, end: &mut TurnEnd) -> Saved {
        if end.kept == Kept::AllButTheQuestion {
            let is_hidden = self.refuse().await;
            if !is_hidden && self.saved_question().is_none() {
                self.keep(end);
            }
            return Saved {
                is_hidden,
                ..Saved::default()
            };
        }
        self.hide_keys(&mut end.added).await;
        let saved = self.save_new(&mut end.added, &end.after_question).await;
        let problem = saved.err().map(|problem| {
            log_unsaved(&problem);
            self.keep(end);
            problem.cause()
        });
        let question = self.saved_question();
        Saved {
            turn: question.map(|question| saved_turn(end, question)),
            problem,
            is_hidden: false,
        }
    }

    fn saved_question(&self) -> Option<MessageId> {
        let state = self.state();
        let (row, _) = state.running.as_ref()?.question.as_ref()?;
        Some(*row)
    }

    /// Writes the parts of the answer that the running turn has up to now into the file.
    async fn save_parts(&self) -> Result<(), StorageError> {
        let parts = self.with_turn(|turn| {
            let (added, after_question) = turn.unsaved();
            (mem::take(added), after_question.to_owned())
        });
        let Some((mut added, after_question)) = parts else {
            return Ok(());
        };
        self.hide_keys(&mut added).await;
        let saved = self.save_new(&mut added, &after_question).await;
        self.with_turn(|turn| *turn.unsaved().0 = added);
        saved
    }

    /// Takes the keys out of the texts of the model that the file does not have yet.
    async fn hide_keys(&self, added: &mut [Added]) {
        let Some(agent) = &self.about.agent else {
            return;
        };
        let texts = added.iter_mut().filter(|added| added.is_text_of_model());
        let (messages, texts): (Vec<_>, Vec<_>) = texts
            .map(|added| {
                let text = added.message.content.to_string();
                (&mut added.message, text)
            })
            .unzip();
        if texts.is_empty() {
            return;
        }
        for (message, text) in messages.into_iter().zip(without_keys(agent, texts).await) {
            message.content = text.into();
            message.stored = Arc::clone(&message.content);
        }
    }

    /// Writes the new ones of these messages after the last row of the turn, and marks them with their rows. The question
    /// gets the text after it too.
    async fn save_new(
        &self,
        added: &mut [Added],
        after_question: &str,
    ) -> Result<(), StorageError> {
        let new: Vec<_> = added
            .iter_mut()
            .filter(|added| added.saved().is_none())
            .collect();
        let rows: Vec<_> = new.iter().map(|added| saved::answer(added)).collect();
        let text = self.text_of_question() + after_question;
        let question = {
            let state = self.state();
            let running = state.running.as_ref();
            running.and_then(|running| running.question.clone())
        };
        let is_saved = question.as_ref().is_some_and(|(_, saved)| **saved == *text);
        let message = self.question(&text).filter(|_| !is_saved);
        if rows.is_empty() && message.is_none() {
            return Ok(());
        }
        let (id, answers) = (self.part(), rows.clone());
        let work = move |store: &mut Store| {
            let question = message.as_ref().map(|message| TurnQuestion {
                message,
                saved: question.as_ref().map(|(row, text)| (*row, &**text)),
            });
            store.append_answers(&id, question, &answers)
        };
        let mut appended = self.storage.write(work).await?;
        // A question that was not there before comes first.
        let has_new_question = appended.len() > rows.len();
        let new_question = has_new_question.then(|| appended.remove(0).id);
        if let Some(running) = &mut self.state().running {
            let old = running.question.as_ref().map(|(row, _)| *row);
            let row = new_question.or(old);
            running.question = row.map(|row| (row, text.into()));
        }
        for ((added, row), appended) in new.into_iter().zip(rows).zip(appended) {
            added.logged = Some(Box::new(LoggedRow {
                row,
                saved: Some(appended),
            }));
        }
        Ok(())
    }

    /// Takes a question that the model did not want to answer away from the model. As in Hermes, the person does not
    /// hear of a problem with this. Returns whether it worked. The log lines are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    async fn refuse(&self) -> bool {
        let part = self.part();
        let id = part.clone();
        let work = move |store: &mut Store| store.refuse_question(&id, REFUSED_NOTE);
        match self.storage.write(work).await {
            Ok(true) => return true,
            Ok(false) => {}
            Err(problem) => {
                tracing::debug!(
                    target: "gateway.session",
                    parent: None,
                    "retain_refused_turn_for_display: failed: {problem}"
                );
            }
        }
        tracing::warn!(
            target: "gateway.run",
            parent: None,
            "content-policy refusal: could not retain the refused turn for {part} (rewind found none); the chat may \
             stay locked until the user runs /undo"
        );
        false
    }

    /// Keeps the chat with the turn in memory for the next one, because the file did not take the turn.
    fn keep(&self, end: &TurnEnd) {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return;
        };
        let mut chat = mem::take(&mut running.history);
        let place = running.admission;
        let NewMessage {
            text,
            text_for_model,
            ..
        } = &state.admissions[place].message;
        let text = text_for_model.as_ref().unwrap_or(text).readable().trim();
        let asked = text.to_owned() + &end.after_question;
        chat.push(Message::new(Role::User, &asked));
        chat.extend(end.added.iter().map(Added::in_next_turn));
        state.kept = Some(chat);
    }

    /// Writes what the turn used into the file. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn save_usage(&self, end: &TurnEnd) {
        let Some(route) = self.about.route.as_ref().ok().filter(|_| end.counted > 0) else {
            return;
        };
        let tokens = wire::Usage::from(end.usage);
        let usage = TurnUsage {
            model: route.model.clone(),
            provider: route.provider.clone(),
            base_url: route.base_url.clone(),
            calls: end.counted,
            input: tokens.input_tokens,
            output: tokens.output_tokens,
            cache_read: tokens.cache_read_tokens,
            cache_write: tokens.cache_write_tokens,
            reasoning: tokens.reasoning_tokens,
        };
        let part = self.part();
        let id = part.clone();
        let work = move |store: &mut Store| store.add_usage(&id, &usage);
        if let Err(problem) = self.storage.write(work).await {
            tracing::warn!(
                target: "hermes_state",
                parent: None,
                "async token accounting: apply failed (session={part}): {problem}"
            );
        }
    }

    /// Writes the route of the chat into the file. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn save_route(&self) {
        let (id, part) = (self.about.saved_id.clone(), self.part());
        let route = SavedRoute::local(&id, &self.about.owner);
        let key = route.session_key.clone().unwrap_or_default();
        let work = move |store: &mut Store| store.set_route(&id, &part, &route);
        if let Err(problem) = self.storage.write(work).await {
            tracing::debug!(
                target: "gateway.session",
                "Gateway session peer record failed for {key}: {problem}"
            );
        }
    }

    fn settlement(&self, stop_notice: Option<&'static str>) -> Option<Settlement> {
        let state = self.state();
        let running = state.running.as_ref()?;
        let note = |text| (running.last_row, saved::answer(&Added::no_answer(text)));
        Some(Settlement {
            admission: state.admissions[running.admission].id.clone(),
            stop_note: stop_notice.map(note).map(Arc::new),
        })
    }

    /// Writes the end of the turn into the file. Returns the number of turns that ended.
    async fn write_end(&self, settlement: &Settlement) -> Result<i64, StorageError> {
        let (id, part) = (self.about.saved_id.clone(), self.part());
        let note = settlement.stop_note.clone();
        let work = move |store: &mut Store| store.end_turn(&id, &part, note.as_deref());
        self.storage.write(work).await
    }

    /// Writes the end of the turn, also with a second and a third try. The log lines are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    async fn settle(&self, settlement: &Settlement) -> Result<i64, StorageError> {
        let admission = &settlement.admission;
        let mut pauses = PAUSES_AT_THE_END.into_iter();
        loop {
            let problem = match self.write_end(settlement).await {
                Ok(revision) => return Ok(revision),
                Err(problem) => problem,
            };
            let Some((error, pause)) = problem.repr().zip(pauses.next()) else {
                if !problem.is_disk_full() {
                    tracing::error!(
                        target: "gateway.session_settlement_recovery",
                        parent: None,
                        "Settlement or publication of admission {admission} failed: {problem}"
                    );
                }
                return Err(problem);
            };
            tracing::warn!(
                target: "gateway.session_settlement_recovery",
                parent: None,
                "Settlement of admission {admission} deferred by storage ({error}); retrying in {:.1}s",
                pause.as_secs_f64()
            );
            tokio::time::sleep(pause).await;
        }
    }

    /// Tells the person what the full disk did to the answer. The texts are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    fn explain_full_disk(&self, settlement: &Settlement, saved: &Saved) -> String {
        tracing::warn!(
            target: "gateway.session_settlement_recovery",
            parent: None,
            "Admission {}: the disk is full; its reply is shown unsaved and settlement retries with backoff up to \
             {:.0}s until space is freed",
            settlement.admission,
            PAUSES_OF_FULL_DISK.end().as_secs_f64()
        );
        let home = &self.about.gateway.shown_home;
        if saved.has_the_answer() {
            format!(
                "The disk holding {home} is full, so Hermes could not record how this turn ended. The reply is in \
                 the session history; Hermes will record the rest once some disk space is free."
            )
        } else {
            format!(
                "The disk holding {home} is full, so this reply was not saved to the session history. Free some disk \
                 space before you send another message."
            )
        }
    }

    /// Tries to write the end of the turn until the disk has space again, or the gateway stops. Returns whether the file
    /// has the end. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn settle_when_there_is_space(&self, settlement: &Settlement) -> bool {
        let admission = &settlement.admission;
        let mut last = Duration::ZERO;
        let mut pause = longer(&mut last, &PAUSES_OF_FULL_DISK);
        let revision = loop {
            tokio::select! {
                () = self.halt.token.cancelled() => {
                    log_the_interrupt();
                    return false;
                }
                () = tokio::time::sleep(pause) => {}
            }
            let problem = match self.write_end(settlement).await {
                Ok(revision) => break revision,
                Err(problem) => problem,
            };
            let Some(error) = problem.repr() else {
                tracing::error!(
                    target: "gateway.session_settlement_recovery",
                    parent: None,
                    "Settlement or publication of admission {admission} failed: {problem}"
                );
                return false;
            };
            pause = longer(&mut last, &PAUSES_OF_FULL_DISK);
            tracing::debug!(
                target: "gateway.session_settlement_recovery",
                parent: None,
                "Settlement of admission {admission} still deferred by storage ({error}); retrying in {:.0}s",
                pause.as_secs_f64()
            );
        };
        let mut state = self.state();
        state.revision = revision.into();
        let mut admissions = state.admissions.iter_mut();
        let ended = admissions.find_map(|known| match &mut known.progress {
            Progress::Ended(_, ended) if known.id == *admission => Some(ended),
            _ => None,
        });
        if let Some(ended) = ended {
            self.log_delivery(&ended.end.closing_text());
            // A lost answer stays lost.
            if ended.saved.has_the_answer() {
                ended.storage_warning = None;
            }
        }
        true
    }

    /// Ends the running turn, and returns the place of its message. The warnings are the one for the receipt, and the
    /// one for the last event.
    fn announce_end(
        &self,
        end: TurnEnd,
        saved: Saved,
        history: usize,
        (storage_warning, warning): (Option<String>, Option<String>),
        revision: Option<i64>,
        joined: bool,
    ) -> Option<usize> {
        let mut state = self.state();
        let running = state.running.as_ref()?;
        let (place, began) = (running.admission, running.began);
        if let Some(revision) = revision {
            state.revision = revision.into();
        }
        self.publish_usage(&mut state, place);
        let id = state.admissions[place].id.clone();
        let submission_id = state.admissions[place].message.submission_id.clone();
        let text = end.closing_text();
        self.log_end(&end, began.elapsed());
        if revision.is_some() {
            self.log_delivery(&text);
        }
        let (outcome, status) = match end.outcome {
            Outcome::Completed => ("completed", "complete"),
            Outcome::Failed => ("failed", "error"),
            Outcome::Interrupted => ("cancelled", "interrupted"),
        };
        let message = &state.admissions[place].message;
        let ended = Ended {
            part: state.part.id.clone(),
            question: question_in_result(message, &end, joined),
            messages: saved::in_result(&end.added, Timestamp::now()),
            history,
            usage: state.usage.tokens(),
            storage_warning,
            saved,
            end,
        };
        let route = self.about.route.as_ref().ok();
        let is_failed = ended.end.outcome == Outcome::Failed;
        let is_settled = ended.storage_warning.is_none() && ended.end.kept != Kept::Nothing;
        let complete = TurnComplete {
            text: &text,
            content: &text,
            admission_id: &id,
            outcome,
            status,
            failure_reason: match &ended.storage_warning {
                Some(_) => Some("disk_full"),
                None => ended.end.failure_reason,
            },
            error_surface: is_failed.then(|| ended.end.error_surface(route)),
            warning,
            unsaved: ended.saved.problem,
            persisted_turn: ended.saved.turn.as_ref().map(|turn| SavedTurnEvent {
                turn,
                submission_id: &submission_id,
            }),
            usage: (ended.end.has_run).then(|| StatusBar::from(&self.usage(&state))),
        };
        // The JSON is ready before the state changes, but a client asks for the result as soon as it sees the last
        // event, so the result comes first.
        let complete = to_raw_value(&complete);
        let generation = state.generation;
        state.admissions[place].progress = Progress::Ended(generation, Box::new(ended));
        // Under the same lock: who sees the end can stop the gateway at once, and then no turn may run any more.
        state.running = None;
        state.is_claimed = !is_settled;
        self.turns_changed.notify_one();
        match complete {
            Ok(complete) => {
                self.publish(&mut state, Some(place), "message.complete", &complete);
            }
            Err(error) => {
                tracing::error!(target: "tui_gateway.ws", "frame serialization failed error={error}");
            }
        }
        Some(place)
    }

    /// Tells the person that the answer is not in the file.
    async fn warn_unsaved(&self, cause: &'static str) -> String {
        let gateway = Arc::clone(&self.about.gateway);
        let notice = move || {
            Notices::new(&gateway.profile_name, &gateway.home, &gateway.shown_home)
                .unsaved_reply(cause)
        };
        spawn_blocking(notice).await.unwrap_or_default()
    }

    fn log_end(&self, end: &TurnEnd, time: Duration) {
        let (chat, calls) = (&self.about.id, end.calls);
        let length = end.response.chars().count();
        if let (Some(reason), Ok(route)) = (end.exit_reason, &self.about.route) {
            tracing::info!(
                target: "agent.conversation_loop",
                "Turn ended: reason={reason} model={} api_calls={calls} response_len={length} session={chat}",
                route.model
            );
        }
        tracing::info!(
            target: "gateway.run",
            parent: None,
            "response ready: platform=local chat={chat} session=agent:main:local:dm:{chat} time={:.1}s \
             api_calls={calls} response={length} chars",
            time.as_secs_f64()
        );
    }

    /// Hermes hands the answer over only when the end of the turn is in the file.
    fn log_delivery(&self, text: &str) {
        tracing::info!(
            target: "gateway.platforms.base",
            parent: None,
            "[Local] Sending response ({} chars) to {}",
            text.chars().count(),
            self.about.id
        );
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
                Progress::Ended(_, ended) => Some(ended.end.outcome),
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
        self.send_to_watchers(state, frame);
    }

    fn publish_usage(&self, state: &mut State, place: usize) {
        let numbers = self.usage(state);
        let update = UsageUpdate {
            usage: StatusBar::from(&numbers),
            stats: numbers,
        };
        self.publish(state, Some(place), "session.usage", &update);
    }

    /// Sends one event to all watchers. `place` is the message that the event is about. Returns whether
    /// there is a client that can get it.
    fn publish(
        &self,
        state: &mut State,
        place: Option<usize>,
        kind: &'static str,
        payload: &impl Serialize,
    ) -> bool {
        let sequence = state.sequence.advance();
        if !is_part_of_an_answer(kind) {
            state.durable = sequence;
        }
        let frame = self.event(state, place, sequence, kind, payload);
        self.send_to_watchers(state, frame)
    }

    fn send_to_watchers(&self, state: &mut State, frame: serde_json::Result<String>) -> bool {
        let frame = match frame {
            Ok(frame) => Utf8Bytes::from(frame),
            Err(error) => {
                tracing::error!(target: "tui_gateway.ws", "frame serialization failed error={error}");
                return false;
            }
        };
        let chat = &self.about.id;
        let sequence = state.sequence;
        let gap = || {
            let gap = wire::replay_gap(chat, &self.replay_epoch, sequence);
            Utf8Bytes::from(gap.to_string())
        };
        // A connection that ends leaves the chat itself, see `Session::forget`.
        state
            .watchers
            .retain(|watcher| watcher.outbox.event(chat, frame.clone(), gap));
        state
            .watchers
            .iter()
            .any(|watcher| !watcher.outbox.is_closed())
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

    fn result(&self, ended: &Ended) -> serde_json::Result<Box<RawValue>> {
        let end = &ended.end;
        if !end.has_run {
            return to_raw_value(&json!({
                "final_response": "", "completed": false, "failed": true, "error": end.closing_text(),
                "messages": [], "_messages_are_turn_suffix": true,
            }));
        }
        let route = self.about.route.as_ref().ok();
        to_raw_value(&TurnResult {
            final_response: &end.response,
            completed: end.outcome == Outcome::Completed,
            failed: end.outcome == Outcome::Failed,
            partial: end.is_partial,
            interrupted: end.outcome == Outcome::Interrupted,
            error: end.error.as_deref(),
            failure_reason: end.failure_reason,
            failure_retryable: end.can_retry,
            failure_resets_at: end.resets_at,
            turn_exit_reason: end.exit_reason,
            question: ended.question.as_ref(),
            messages: &ended.messages,
            has_only_the_turn: true,
            history_offset: ended.history,
            persisted_turn: ended.saved.turn.as_ref(),
            storage_warning: ended.storage_warning.as_deref(),
            session_id: ended.part.as_str(),
            model: route.map(|route| route.model.as_str()),
            provider: route.map(|route| route.provider.as_str()),
            api_calls: end.calls,
            tokens: ended.usage.into(),
            estimated_cost_usd: 0.0,
            cost_status: "unknown",
            cost_source: "none",
        })
    }
}

/// The tokens of the turn. A turn that did not begin has none.
fn usage_of(ended: &Ended) -> serde_json::Result<Box<RawValue>> {
    if ended.end.has_run {
        to_raw_value(&wire::Usage::from(ended.end.usage))
    } else {
        to_raw_value(&json!({}))
    }
}

/// Nobody can read the chat.
struct NoHistory;

/// Makes a pause two times as long, but not shorter or longer than `allowed`.
fn longer(pause: &mut Duration, allowed: &RangeInclusive<Duration>) -> Duration {
    *pause = (*pause * 2).clamp(*allowed.start(), *allowed.end());
    *pause
}

/// The text for a message that the model did not want to answer. It is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const REFUSED_NOTE: &str =
    "This message was refused by the model's safety filter — try a different query.";

fn log_unsaved(problem: &StorageError) {
    tracing::warn!(target: "run_agent", "Session DB append_message failed: {problem}");
}

/// The question with both texts, if the model got another text than the person wrote. As in Hermes, a turn that did not
/// come to its normal end has the text for the model two times.
fn question_in_result(message: &NewMessage, end: &TurnEnd, joined: bool) -> Option<Value> {
    // A question joined into an older one has no other text left on the row the model sees.
    if joined {
        return None;
    }
    let is_whole = end.kept != Kept::AllButTheQuestion && end.after_question.is_empty();
    let text = message.text.readable();
    let for_model = message.text_for_model.as_ref().map(WireText::readable);
    let for_model = for_model.filter(|for_model| *for_model != text && is_whole)?;
    let shown = end.exit_reason.map_or(for_model, |_| text);
    Some(json!({"role": "user", "content": shown, "api_content": for_model}))
}

/// Hermes: `agent/persisted_turn_receipt.py`.
fn saved_turn(end: &TurnEnd, question: MessageId) -> SavedTurn {
    let row = |added: &Added| added.saved().map(|row| row.id.get());
    let rows = || end.added.iter().filter_map(row);
    let is_from_user = |added: &&Added| added.message.role == Role::User;
    let of_the_user = end.added.iter().filter(is_from_user).map(row);
    // The person can see more than the last message has, for example an answer in two parts.
    let last = end.added.last().filter(|last| {
        end.outcome == Outcome::Completed
            && last.message.role == Role::Assistant
            && last.message.of_tools.is_empty()
            && *last.message.content == *end.response
    });
    let final_row = last.and_then(row);
    SavedTurn {
        row_ids: iter::once(question.get()).chain(rows()).collect(),
        complete: final_row.is_some() && !end.added.iter().any(|added| is_from_user(&added)),
        user_row_id: question.get(),
        user_row_ids: iter::once(Some(question.get()))
            .chain(of_the_user)
            .collect(),
        final_assistant_row_id: final_row,
    }
}

/// The texts as the chat keeps them. If that fails, they are lost, because one of them can have a key.
async fn without_keys(agent: &Arc<ChatAgent>, texts: Vec<String>) -> Vec<String> {
    let (agent, number) = (Arc::clone(agent), texts.len());
    let clean = move || texts.iter().map(|text| agent.without_keys(text)).collect();
    let clean = spawn_blocking(clean).await;
    clean.unwrap_or_else(|_| vec![String::new(); number])
}

fn to_body(question: &Question, route: &Route) -> ControlFlow<Stop, Vec<u8>> {
    match question.to_json(route) {
        Ok(body) => ControlFlow::Continue(body),
        Err(error) => ControlFlow::Break(Stop::NoRoute(format!(
            "the question has no form as JSON: {error}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes logs the claim gate and leaves the message queued when the stop has begun.
    #[tokio::test]
    async fn a_queued_message_pauses_when_the_stop_began() {
        use std::{path::PathBuf, sync::Arc};

        use ferrmes_storage::StoreOptions;
        use ferrmes_types::SessionId as SavedId;
        use serde_json::Map;
        use tokio::sync::Notify;
        use tokio_util::sync::CancellationToken;

        use super::super::{
            Identity,
            ids::{Generation, InstanceId, ProfileId, Revision, SessionId},
            storage::Storage,
        };

        let home = tempfile::tempdir().unwrap();
        let storage = Storage::open(home.path().join("state.db"), StoreOptions::default())
            .await
            .unwrap();
        let saved = SavedId::new("chat").unwrap();
        let token = CancellationToken::new();
        token.cancel();
        let session = Session::new(
            About {
                id: SessionId::from("chat".to_owned()),
                saved_id: saved.clone(),
                part: Part {
                    id: saved,
                    started_at: 1.0,
                },
                request: Request::Known(Map::new()),
                gateway: Arc::new(Identity {
                    instance_id: InstanceId::from("run".to_owned()),
                    profile_id: ProfileId::from(home.path().display().to_string()),
                    profile_name: "desk".to_owned(),
                    user: "uid:1".to_owned(),
                    home: PathBuf::from(home.path()),
                    shown_home: "~".to_owned(),
                }),
                owner: "uid:1".to_owned(),
                source: "cli".to_owned(),
                cwd: None,
                route: Err("no model".to_owned()),
                agent: None,
            },
            (Generation::default(), Revision::default()),
            Arc::new(storage),
            token,
            Arc::new(Halt::default()),
            Arc::new(Notify::new()),
        );
        let mut state = session.state();
        let paused = session.paused_for_drain(&mut state, true);
        assert!(paused);
        assert!(!state.has_worker);
    }

    /// Hermes `STREAMING_EVENT_TYPES`: a finished event is a change of the chat. A token is not.
    #[test]
    fn a_finished_event_is_not_part_of_an_answer() {
        assert!(!is_part_of_an_answer("message.complete"));
        assert!(is_part_of_an_answer("message.delta"));
        assert!(is_part_of_an_answer("reasoning.delta"));
        assert!(is_part_of_an_answer("thinking.delta"));
    }

    /// The seconds are those of `_CLAIM_RETRY_MIN_S` and `_CLAIM_RETRY_MAX_S` in Hermes.
    #[test]
    fn a_turn_that_cannot_start_waits_longer_each_time_and_at_most_5_seconds() {
        let mut last = Duration::ZERO;
        let pauses = [0.25, 0.5, 1.0, 2.0, 4.0, 5.0, 5.0];
        let found = pauses.map(|_| longer(&mut last, &PAUSES_AT_THE_START).as_secs_f64());
        assert_eq!(found, pauses);
    }
}
