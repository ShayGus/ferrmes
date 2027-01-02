//! One chat: its text, its waiting messages, and the connections that watch it.
//!
//! A chat runs one turn at a time. A turn takes the oldest waiting message, asks the model, and
//! sends each step to all connections that watch the chat. The text of the chat is in `state.db`, and the session
//! reads it from there each time. The waiting messages live only in memory. The file has each message that got its turn,
//! so that the next gateway finds a turn that has no end.

use std::{
    array,
    collections::BTreeSet,
    iter, mem,
    ops::{ControlFlow, RangeInclusive},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, atomic::AtomicBool},
    time::{Duration, Instant, SystemTime},
};

use axum::extract::ws::Utf8Bytes;
use chrono::Local;
use ferrmes_prompt::SESSION_EPOCH_KEY;
use ferrmes_storage::{
    AdmissionError, LostTurn, NextPart, Notices, SettleAdmission, Store, StoreError, TurnOutcome,
    TurnQuestion, TurnUsage,
};
use ferrmes_tools::{LoggedRow, NO_TURN_LIMIT};
use ferrmes_types::{
    BatchMessage, Json, JsonObject, MessageId, MessageUid, ModelConfig, Route as SavedRoute,
    Session as SavedSession, SessionId as SavedId, StoredMessage, Timestamp,
};
use jiff::ZonedDateTime;
use serde::Serialize;
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use tokio::{sync::Notify, task::spawn_blocking};
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use self::{
    questions::Questions,
    row::{Activity, Close},
};
use super::{
    Identity,
    active_sessions::{ActiveSessions, Claim, Slot},
    agent::{Before, ChatAgent, Notes, SavedHead, ToSave, ToolTurn},
    config::Route,
    dialect::Thinking,
    ids::{
        AdmissionId, Epoch, Generation, Revision, Sequence, SessionId, SubmissionId,
        SubscriptionId, random_hex,
    },
    llm::{
        AnswerForm, Answered, Ending, LlmClient, LlmError, Message, Part as AnswerPart, Question,
        Role,
    },
    network,
    outbox::Outbox,
    reasoning::{Carriers, Refusals, Thoughts},
    recovery::{Health, Notice, Sent, Step},
    rpc::{Answer, Refusal},
    saved::{self, Asked, LastResult, Past},
    storage::{Storage, StorageError},
    text::WireText,
    turn::{
        Added, GATEWAY_RESTARTS, GATEWAY_STOPS, Joins, Kept, Life, NO_MODEL_WITHOUT_PLACE, Places,
        Stop, Turn, TurnEnd,
    },
    usage::{self, ChatUsage, TokenUsage},
    windows::tell_of_window,
    wire::{
        self, CallBegins, Event, EventParams, EventSource, ExecutionHandle, Line, Now, OfWholeTurn,
        Outcome, PendingMessage, Printed, QueueInfo, Receipt, ReceiptWithResult, SavedTurn,
        SavedTurnEvent, SessionRef, SessionUsage, Snapshot, SnapshotInfo, Status, StatusBar,
        StepStart, TextDelta, TurnComplete, TurnResult, TurnStart, UsageUpdate, WholeText,
    },
};

mod api;
mod chat_app;
mod commands;
mod guide;
mod limit;
mod lost;
mod naming;
mod questions;
mod row;
mod tools;
mod waiting;

use guide::Guide;
use waiting::Waits;

pub(super) use api::{
    ApiTurn, BreaksOff, Late, Observed, Observer, Observers, QuestionFrom, ToolCall, Wants,
};
use api::{Later, ProgressOfTurn};
pub(super) use chat_app::{ChatApp, EndOfTurn, Inbound};
pub(super) use commands::YoloChange;
pub(super) use lost::{
    AUTOMATION_INTERRUPTED_NOTICE, boundary as lost_turn_boundary, boundary_with, is_unattended,
    look_at_lost_turns,
};
pub(super) use naming::OnTitle;
pub(super) use questions::{TakesQuestions, scope_in, warn_unsaved};
pub(super) use row::finish_old_closes;

/// How often a client that opens a chat reads it again because it changed on the way, as in Hermes.
const READS: usize = 8;

/// The number of an event of this kind.
fn next_sequence(state: &mut State, kind: &str) -> Sequence {
    let sequence = state.sequence.advance();
    if !is_part_of_an_answer(kind) {
        state.durable = sequence;
    }
    sequence
}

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

/// The pauses of one turn that cannot start because the file does not take a change. The log lines are from Hermes (MIT,
/// see test-kit/HERMES-LICENSE).
#[derive(Default)]
pub(in crate::gateway) struct ClaimPauses {
    last: Duration,
    last_of_full_disk: Duration,
    has_warned: bool,
}

impl ClaimPauses {
    /// How long the turn waits after this error, which the log gets too.
    pub(in crate::gateway) fn after(
        &mut self,
        chat: &str,
        error: &str,
        is_disk_full: bool,
    ) -> Duration {
        if !is_disk_full {
            let pause = longer(&mut self.last, &PAUSES_AT_THE_START);
            tracing::warn!(
                target: "gateway.session_authority",
                parent: None,
                "Session {chat} claim deferred by storage ({error}); retrying in {:.1}s",
                pause.as_secs_f64()
            );
            return pause;
        }
        let pause = longer(&mut self.last_of_full_disk, &PAUSES_OF_FULL_DISK);
        if mem::replace(&mut self.has_warned, true) {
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
                "Session {chat} cannot start a turn: the state volume is full; retrying in {:.1}s (backing off to \
                 {:.0}s)",
                pause.as_secs_f64(),
                PAUSES_OF_FULL_DISK.end().as_secs_f64()
            );
        }
        pause
    }
}

/// The log of Hermes about turns that cannot end.
const THE_END: &str = "gateway.session_settlement_recovery";

/// The pauses of one turn that cannot end for the same reason. The log lines are from Hermes (MIT, see
/// test-kit/HERMES-LICENSE).
pub(in crate::gateway) struct EndPauses {
    admission: String,
    short: array::IntoIter<Duration, 2>,
    last_of_full_disk: Duration,
}

impl EndPauses {
    pub(in crate::gateway) fn of(admission: &impl ToString) -> Self {
        Self {
            admission: admission.to_string(),
            short: [Duration::from_millis(500), Duration::from_secs(2)].into_iter(),
            last_of_full_disk: Duration::ZERO,
        }
    }

    /// How long the turn waits after this error. `None`: there is no other try, except on a full disk.
    pub(in crate::gateway) fn after(&mut self, problem: &StorageError) -> Option<Duration> {
        let Some((error, pause)) = problem.repr().zip(self.short.next()) else {
            if !problem.is_disk_full() {
                self.give_up(problem);
            }
            return None;
        };
        tracing::warn!(
            target: THE_END,
            parent: None,
            "Settlement of admission {} deferred by storage ({error}); retrying in {:.1}s",
            self.admission,
            pause.as_secs_f64()
        );
        Some(pause)
    }

    /// Notes that the disk is full. Returns how long the turn waits then.
    pub(in crate::gateway) fn on_full_disk(&mut self) -> Duration {
        tracing::warn!(
            target: THE_END,
            parent: None,
            "Admission {}: the disk is full; its reply is shown unsaved and settlement retries with backoff \
             up to {:.0}s until space is freed",
            self.admission,
            PAUSES_OF_FULL_DISK.end().as_secs_f64()
        );
        longer(&mut self.last_of_full_disk, &PAUSES_OF_FULL_DISK)
    }

    /// The same for each later error. `None`: the file works again, and does not take the end.
    pub(in crate::gateway) fn after_full_disk(
        &mut self,
        problem: &StorageError,
    ) -> Option<Duration> {
        let Some(error) = problem.repr() else {
            self.give_up(problem);
            return None;
        };
        let pause = longer(&mut self.last_of_full_disk, &PAUSES_OF_FULL_DISK);
        tracing::debug!(
            target: THE_END,
            parent: None,
            "Settlement of admission {} still deferred by storage ({error}); retrying in {:.0}s",
            self.admission,
            pause.as_secs_f64()
        );
        Some(pause)
    }

    fn give_up(&self, problem: &StorageError) {
        tracing::error!(
            target: THE_END,
            parent: None,
            { python.details = problem.log_message() },
            "Settlement or publication of admission {} failed",
            self.admission,
        );
    }

    /// How long the note waits that nobody knows how a turn ended.
    pub(in crate::gateway) fn of_the_note(&mut self, problem: &StorageError) -> Duration {
        if !problem.is_disk_full() {
            return Duration::from_secs(1);
        }
        let is_first = self.last_of_full_disk.is_zero();
        let pause = longer(&mut self.last_of_full_disk, &PAUSES_OF_FULL_DISK);
        if is_first {
            tracing::warn!(
                target: THE_END,
                parent: None,
                "Admission {}: the disk is full; the recovery stamp retries with backoff up to {:.0}s until \
                 space is freed",
                self.admission,
                PAUSES_OF_FULL_DISK.end().as_secs_f64()
            );
        } else {
            tracing::debug!(
                target: THE_END,
                parent: None,
                "Admission {}: the disk is still full; the recovery stamp retries in {:.0}s",
                self.admission,
                pause.as_secs_f64()
            );
        }
        pause
    }
}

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

/// How a turn interacts with the durable `session_admissions` table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum TurnAdmission {
    /// Local RPC turn: `claim_turn` writes a new admission via `store.start_turn` and `write_end`
    /// settles via `store.end_turn`.
    #[default]
    Local,
    /// Durable chat-app turn already claimed via `store.claim_session_input`.
    PreClaimed {
        admission_id: String,
        generation: i64,
    },
    /// Synthetic internal turn (such as `resume_pending` auto-resume) that writes no row to
    /// `session_admissions`.
    InternalNoLedger,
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
    /// Per-turn reply surface (`cli`, `tui`, `desktop`, `acp`, `hud`, `voice-live`), if sent.
    pub(super) surface: Option<String>,
    pub(super) admission: TurnAdmission,
}

/// What all chats of a gateway share.
pub(super) struct Shared {
    pub(super) storage: Arc<Storage>,
    pub(super) drain: CancellationToken,
    pub(super) halt: Arc<Halt>,
    pub(super) turns_changed: Arc<Notify>,
    pub(super) active: Arc<ActiveSessions>,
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
    active: Arc<ActiveSessions>,
    chat_app: RwLock<Option<Arc<ChatApp>>>,
    /// See [`Session::leave_server`].
    is_leaving: AtomicBool,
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
    /// When the last turn ended.
    ended: Option<Instant>,
    /// Whether a task works on the waiting messages.
    has_worker: bool,
    questions: Questions,
    /// A message was taken, and its end is not settled yet. Also true while the end waits for space on the disk, and
    /// while the chat gets its next part.
    is_claimed: bool,
    /// The chat with the last turn, if the file did not take that turn. The next turn uses it, as in Hermes.
    kept: Option<Vec<Message>>,
    usage: ChatUsage,
    /// Tools ran since the last text for the clients.
    needs_break: bool,
    refused: Refused,
    /// The model behind the last answer, if a proxy named one.
    served_model: Option<String>,
    /// What the chat knows about its model server. During a turn, the turn has it.
    health: Health,
    activity: Activity,
    /// What the turn of a program did last, see [`Session::progress_of`].
    progress: Option<ProgressOfTurn>,
    later: Later,
    /// The last client closed the chat, and it did not end yet.
    close: Option<Arc<Close>>,
}

/// What the running turn did, as in `get_activity_summary` in `run_agent.py`.
pub(super) struct Work {
    pub(super) last: String,
    pub(super) calls: i64,
    /// The most requests of the turn.
    pub(super) most: i64,
}

impl Work {
    /// `format_iteration_progress`
    pub(super) fn iteration(&self) -> String {
        let Self { calls, most, .. } = self;
        match *most {
            NO_TURN_LIMIT => format!("iteration {calls}"),
            most => format!("iteration {calls}/{most}"),
        }
    }
}

/// What the model server refused in the requests of the chat.
#[derive(Default)]
struct Refused {
    /// What the requests say about thoughts after the server refused what the settings say.
    thinking: Option<Thinking>,
    /// The model cannot answer without thoughts.
    needs_thoughts: bool,
    /// The server does not say the number of tokens.
    counts_no_tokens: bool,
    /// The fields for older thoughts. `None` before the first look into the file.
    fields: Option<Refusals>,
}

struct Watcher {
    subscription: SubscriptionId,
    outbox: Outbox,
}

struct Admission {
    id: AdmissionId,
    /// The place of the message in the chat.
    sequence: i64,
    message: NewMessage,
    progress: Progress,
}

enum Progress {
    Queued,
    Started(Generation),
    Ended(Generation, Box<Ended>),
    /// The gateway with this number ended in the middle of the turn.
    Unknown(Generation, Epoch),
    /// The same, and a person knows about it.
    Discarded(Generation, Epoch),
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
    /// What the person said to the turn after its last request.
    unheard: Option<String>,
    /// The same in a turn of a program.
    late: Option<Late>,
    /// Whether the admission row was durably settled in `state.db`.
    admission_settled: bool,
    /// The result of the turn, if the file did not take it.
    unsaved: Option<Arc<Json>>,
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

/// Who ends a turn. The words are from Hermes (MIT, see test-kit/HERMES-LICENSE).
#[derive(Clone, Copy)]
pub(in crate::gateway) enum StopCause {
    Person,
    /// The turn makes place for a newer message.
    NewMessage,
    /// The turn did nothing for too long.
    Silence,
    Gateway,
}

impl StopCause {
    /// What the model reads about a tool that had to stop.
    fn reason(self) -> &'static str {
        match self {
            Self::Person => "explicit stop requested",
            Self::NewMessage => "user sent a new message",
            Self::Silence => "gateway inactivity watchdog",
            Self::Gateway => "gateway shutdown",
        }
    }

    /// The part of the gateway that ends the turn, if it is no person. Hermes: `interrupt_issuer` in
    /// `agent/interrupt_control.py`.
    const fn issuer(self) -> Option<&'static str> {
        match self {
            Self::Person | Self::NewMessage => None,
            Self::Silence => Some("gateway_inactivity_watchdog"),
            Self::Gateway => Some("gateway_shutdown"),
        }
    }

    fn log(self) {
        let kind = match self {
            Self::NewMessage => "soft",
            Self::Person | Self::Silence | Self::Gateway => "hard",
        };
        let reason = self.reason();
        tracing::info!(target: "run_agent", parent: None, "Interrupt requested ({kind}): {reason}");
    }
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

    /// Waits. Returns true if the gateway ends its turns before.
    pub(super) async fn comes_within(&self, pause: Duration) -> bool {
        let cancelled = self.token.cancelled();
        tokio::time::timeout(pause, cancelled).await.is_ok()
    }

    /// What a person reads about a turn that this ended.
    fn notice(&self) -> Option<&'static str> {
        self.notice.get().copied()
    }
}

/// The end of a turn that the file does not have yet.
struct Settlement {
    admission: AdmissionId,
    outcome: TurnOutcome,
    mode: TurnAdmission,
    /// Says that the gateway stopped the turn.
    stop_note: Option<Arc<(i64, BatchMessage)>>,
    /// What a program gets that asks for the answer later.
    result: Option<Arc<Json>>,
}

impl Saved {
    fn note_joined(&mut self, joins: Joins) {
        match joins {
            Joins::Nothing => {}
            // Only a turn that leaves all messages before it as they were is complete in Hermes.
            Joins::Older => {
                if let Some(turn) = &mut self.turn {
                    turn.complete = false;
                }
            }
            Joins::Question => self.turn = None,
        }
    }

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
    /// The chat before the question.
    history: Vec<Message>,
    /// Whether the file had no messages of the chat before.
    is_first: bool,
    unanswered: Option<LastResult>,
    notes: Notes,
    /// The start of each request.
    system: Option<Arc<str>>,
    tools: Arc<[Value]>,
    turn: Turn,
    cancel: CancellationToken,
    /// Who stopped the turn. `None` also when the gateway ends all turns.
    stopped_by: Option<StopCause>,
    /// Says that the gateway stopped the turn.
    stop_notice: Option<&'static str>,
    /// What the person reads of a turn that did nothing for too long.
    gave_up: Option<String>,
    began: Instant,
    /// When the turn last did something.
    heard: tokio::time::Instant,
    /// When the last part of the running answer came.
    last_part: Option<tokio::time::Instant>,
    /// The programs in the background that the chat had before the turn.
    programs: Vec<String>,
    guide: Guide,
    /// The place among the turns of all chats. The bot has the one of a chat app.
    _slot: Option<Slot>,
}

/// The chat before a question.
struct Earlier {
    past: Past,
    /// Why nobody can read it.
    problem: Option<StorageError>,
    /// The chat ended with the same question. The turn answers this one.
    asked: Option<(MessageId, Arc<str>)>,
    /// A program sent the chat.
    is_own: bool,
}

impl Refused {
    fn thinking_for(&self, route: Option<&Route>, is_off_once: bool) -> Thinking {
        if is_off_once && !self.needs_thoughts {
            return Thinking::Off;
        }
        let of_settings = route.map(|route| &route.thinking);
        let usual = self.thinking.as_ref().or(of_settings);
        usual.cloned().unwrap_or(Thinking::Unsaid)
    }

    /// How a request sends the thoughts of older answers.
    fn carriers_for(&self, route: &Route) -> Carriers {
        let refused = self.fields.as_ref().map(|fields| fields.of(route));
        Carriers::of(route).without(refused.unwrap_or_default())
    }
}

impl Running {
    /// Stops the turn, if the gateway did not stop it before.
    fn stop(&mut self, halt: &Halt, cause: StopCause) {
        if !halt.token.is_cancelled() {
            self.stopped_by.get_or_insert(cause);
        }
        self.cancel.cancel();
    }
}

impl Progress {
    fn status(&self) -> Status {
        match self {
            Self::Queued => Status::Queued,
            Self::Started(_) => Status::Started,
            Self::Ended(..) | Self::Discarded(..) => Status::Terminal,
            Self::Unknown(..) => Status::Unknown,
        }
    }

    fn generation(&self) -> Option<Generation> {
        match self {
            Self::Queued => None,
            Self::Started(generation)
            | Self::Ended(generation, _)
            | Self::Unknown(generation, _)
            | Self::Discarded(generation, _) => Some(*generation),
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

    /// Whether a turn runs, waits, did not settle yet, or was lost.
    fn is_busy(&self) -> bool {
        self.running.is_some()
            || self.is_claimed
            || self.has_waiting_message()
            || self.has_lost_turn()
    }
}

impl Session {
    pub(super) fn new(
        about: About,
        turns: (Generation, Revision),
        lost: Vec<LostTurn>,
        shared: Shared,
    ) -> Self {
        let Shared {
            storage,
            drain,
            halt,
            turns_changed,
            active,
        } = shared;
        Self {
            chat_app: RwLock::default(),
            is_leaving: AtomicBool::default(),
            state: Mutex::new(State {
                part: about.part.clone(),
                sequence: Sequence::default(),
                durable: Sequence::default(),
                generation: turns.0,
                revision: turns.1,
                watchers: Vec::new(),
                admissions: lost.into_iter().map(Admission::lost).collect(),
                running: None,
                ended: None,
                has_worker: false,
                questions: Questions::default(),
                is_claimed: false,
                kept: None,
                usage: ChatUsage::default(),
                needs_break: false,
                refused: Refused::default(),
                served_model: None,
                health: Health::default(),
                activity: Activity::default(),
                progress: None,
                later: Later::default(),
                close: None,
            }),
            about,
            storage,
            replay_epoch: random_hex(),
            drain,
            halt,
            turns_changed,
            active,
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

    /// Whether a message waits for its turn, also behind a lost one.
    pub(super) fn has_queue(&self) -> bool {
        self.state().has_waiting_message()
    }

    /// The time since the running turn began, and the time since the model sent something or was asked.
    pub(super) fn running_for(&self) -> Option<(Duration, Duration)> {
        let state = self.state();
        let running = state.running.as_ref()?;
        Some((running.began.elapsed(), running.heard.elapsed()))
    }

    pub(super) fn work_so_far(&self) -> Option<Work> {
        let state = self.state();
        let (calls, most) = state.running.as_ref()?.turn.use_of_limit();
        let last = state.activity.last.clone();
        Some(Work { last, calls, most })
    }

    /// Whether a turn ran since the chat is open here.
    pub(super) fn has_run(&self) -> bool {
        self.state().usage.context().is_some()
    }

    pub(super) fn model(&self) -> Option<&str> {
        self.about.route.as_ref().ok().map(|route| &*route.model)
    }

    /// How many tokens the model of the chat takes.
    pub(super) fn window(&self) -> Result<u64, &str> {
        let route = self.about.route.as_ref().map_err(|problem| &**problem)?;
        Ok(route.window.tokens)
    }

    /// Lets a connection watch the chat, and returns all that it needs to show the chat.
    pub(super) async fn watch(&self, outbox: &Outbox) -> Answer {
        if !self.is_watched_by(outbox) {
            self.follow_settings().await;
        }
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

    /// A client that comes to the chat makes the settings of now count, as a new start of `hermes chat` once did. A turn
    /// that runs or waits keeps the ones that it began with.
    async fn follow_settings(&self) {
        let Some(agent) = &self.about.agent else {
            return;
        };
        let of_chat = Arc::clone(agent);
        let Ok(new) = spawn_blocking(move || of_chat.new_settings()).await else {
            return;
        };
        let state = self.state();
        if !state.is_busy() {
            agent.take_settings(new);
        }
    }

    fn snapshot(
        &self,
        mut state: MutexGuard<'_, State>,
        outbox: &Outbox,
        messages: Vec<saved::ShownRow>,
        saved: &SavedSession,
    ) -> Result<(Box<RawValue>, Option<Arc<Close>>), Refusal> {
        let place = state.place();
        let prompts = self.open_questions(&mut state, place);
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
            authority_epoch: self.about.gateway.epoch,
            replay_epoch: &self.replay_epoch,
            last_sequence: state.sequence,
            revision: state.revision,
            execution_generation: state.generation,
            pending: self.pending(&state),
            prompts,
            open_requests: self.open_sudo_requests(&state),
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
            running.stop(&self.halt, StopCause::Person);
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
        // A PreClaimed chat turn was already claimed in `session_admissions` before drain began.
        let is_preclaimed = matches!(message.options.admission, TurnAdmission::PreClaimed { .. });
        if self.drain.is_cancelled() && !is_preclaimed {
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
                let id = match &message.options.admission {
                    TurnAdmission::PreClaimed { admission_id, .. } => {
                        AdmissionId::from(admission_id.clone())
                    }
                    TurnAdmission::Local | TurnAdmission::InternalNoLedger => {
                        AdmissionId::from(random_hex())
                    }
                };
                let last = state.admissions.last();
                let sequence = last.map_or(0, |admission| admission.sequence) + 1;
                state.admissions.push(Admission {
                    id,
                    sequence,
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
        loop {
            {
                let mut state = self.state();
                self.publish_queue(&mut state, None);
                if state.has_worker {
                    return;
                }
                state.has_worker = true;
            }
            self.answer_all(&llm).await;
            if !self.finish_close().await {
                return;
            }
        }
    }

    async fn answer_all(self: &Arc<Self>, llm: &Arc<LlmClient>) {
        // The lines of the log about a turn have the name of the chat, see `logging`.
        let span = tracing::error_span!("turn", chat = %self.part());
        while let Some(started) = self.start_turn().instrument(span.clone()).await {
            let turn = async {
                let mut naming = None;
                let stop = match started {
                    Ok(cancel) => {
                        let prepared = self.prepare().await;
                        // As in Hermes, a turn without a model leaves no question in the file.
                        if prepared.is_ok() || cancel.is_cancelled() {
                            self.save_question().await;
                        }
                        if let Ok(route) = prepared {
                            naming = self.begin_naming(llm, route).await;
                        }
                        match prepared {
                            _ if cancel.is_cancelled() => {
                                self.stop_cause().log();
                                self.interrupted()
                            }
                            Ok(_) if self.breaks_off().is_some() => {
                                let route = self.route();
                                tracing::error!(target: "gateway.run", parent: None, "Agent error in session {route}");
                                Stop::Broken
                            }
                            Ok(route) => self.ask(llm, route, &cancel).await,
                            Err(problem) => {
                                let route = if problem == NO_MODEL_WITHOUT_PLACE {
                                    format!("agent:main:detached:{}", self.about.id)
                                } else {
                                    self.route()
                                };
                                tracing::warn!(
                                    target: "gateway.run",
                                    parent: None,
                                    "Model resolution failed for session {route}: {problem}",
                                );
                                Stop::NoModel(problem)
                            }
                        }
                    }
                    Err(stop) => stop,
                };
                self.end_turn(stop).await;
                if let Some(naming) = naming {
                    self.finish_naming(naming);
                }
            };
            turn.instrument(span.clone()).await;
        }
    }

    fn breaks_off(&self) -> Option<BreaksOff> {
        self.chat_app()?.api.as_ref()?.breaks_off
    }

    fn stop_cause(&self) -> StopCause {
        let state = self.state();
        let running = state.running.as_ref();
        running
            .and_then(|running| running.stopped_by)
            .unwrap_or(StopCause::Gateway)
    }

    /// The end of a turn that somebody stopped.
    fn interrupted(&self) -> Stop {
        if let Some(running) = &mut self.state().running
            && running.stopped_by.is_none()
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
            running.stop(&self.halt, StopCause::Person);
        }
        Ok(to_raw_value(&ExecutionHandle {
            r#ref: self.reference(),
            instance_id: &self.about.gateway.instance_id,
            authority_epoch: self.about.gateway.epoch,
            revision: state.revision,
            execution_generation: state.generation,
            execution_state: if state.has_lost_turn() {
                "unknown"
            } else if state.running.is_some() {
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

    /// The same for a client. As in Hermes (`gateway/session_results.py`), the stored result has no keys, but the events
    /// of the turn show the text as the model wrote it.
    pub(super) async fn receipt_for_client(
        &self,
        admission: &AdmissionId,
        with_result: bool,
    ) -> Answer {
        let receipt = self.receipt_of(admission, with_result)?;
        let Some(agent) = self.about.agent.clone().filter(|_| with_result) else {
            return Ok(receipt);
        };
        let clean = move || {
            let mut receipt: Value = serde_json::from_str(receipt.get())?;
            if let Some(result) = receipt.get_mut("result") {
                agent.hide_keys_in_result(result);
            }
            to_raw_value(&receipt)
        };
        let clean = spawn_blocking(clean).await;
        Ok(clean.map_err(<serde_json::Error as serde::ser::Error>::custom)??)
    }

    pub(super) fn stats(&self) -> Answer {
        Ok(to_raw_value(
            &self.state().usage.stats(self.about.route.as_ref().ok()),
        )?)
    }

    /// What the model server said last about its limits, and how long it keeps its cache. The lines of `/usage` have
    /// them beside the numbers of [`Self::stats`].
    pub(super) fn server_state(&self) -> (Option<String>, Option<String>) {
        let state = self.state();
        let now = ZonedDateTime::now();
        let limits = state.usage.limits();
        let cache = || {
            let route = self.about.route.as_ref().ok()?;
            state.usage.context()?.cache(route)?.state(&now)
        };
        (
            limits.map(|limits| limits.line(now.timestamp().as_duration().as_secs_f64())),
            cache(),
        )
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
        let is_preclaimed = place.is_some_and(|idx| {
            matches!(
                state.admissions[idx].message.options.admission,
                TurnAdmission::PreClaimed { .. }
            )
        });
        if !is_preclaimed && self.paused_for_drain(&mut state, place.is_some()) {
            return None;
        }
        state.has_worker = place.is_some();
        state.is_claimed = place.is_some();
        place
    }

    /// Starts the turn of the oldest waiting message. Returns the way to stop it.
    async fn start_turn(&self) -> Option<Result<CancellationToken, Stop>> {
        let place = self.take_message()?;
        let Some(generation) = self.claim_turn(place).await else {
            let mut state = self.state();
            state.has_worker = false;
            state.is_claimed = false;
            let admission = &state.admissions[place].message.options.admission;
            if !matches!(admission, TurnAdmission::Local) {
                // Its caller notes the end, so the next turn is not for this message.
                state.admissions.remove(place);
                self.publish_queue(&mut state, None);
            }
            return None;
        };
        let (slot, refusal) = match self.take_slot().await {
            Ok(slot) => (slot, None),
            Err(refusal) => (None, Some(refusal)),
        };
        // A turn that gets no place reads nothing and changes nothing in the chat.
        let history = if refusal.is_some() {
            Ok(Vec::new())
        } else {
            // Without a model there is no agent that works.
            if self.about.route.is_ok() {
                self.does(|| "starting new turn".to_owned());
            }
            self.saved_messages().await
        };
        let is_first = history.as_ref().is_ok_and(Vec::is_empty);
        let mut state = self.state();
        let before = self.before(history, &state.admissions[place].message);
        let (past, problem, is_own) = (before.past, before.problem, before.is_own);
        state.generation = generation.into();
        state.admissions[place].progress = Progress::Started(state.generation);
        let message = &state.admissions[place].message;
        let stored = message.text.readable();
        let for_model = message.text_for_model.as_ref();
        // The text of a chat app already has a note about a turn that did not end.
        let tells_it_itself = self
            .chat_app()
            .is_some_and(|chat| chat.api.is_none() || for_model.is_some());
        let for_model = for_model.map(WireText::readable);
        let asked = Message::asked(stored, for_model);
        let length = stored.chars().count();
        let is_finite = message.options.is_finite == Some(true);
        let history = past.messages;
        // As in Hermes, the longer chat counts. Another program can add messages to the one in the file.
        let kept = state
            .kept
            .take_if(|_| problem.is_none() && refusal.is_none());
        let kept = kept.filter(|kept| kept.len() > history.len() && !is_own);
        let history = kept.unwrap_or(history);
        let health = mem::take(&mut state.health);
        let new_turn = if is_own { Turn::after } else { Turn::new };
        let mut turn = new_turn(history.clone(), asked, health);
        if state.needs_break {
            turn.set_needs_break();
        }
        if let Some(kind) = self.chat_app().and_then(|chat| chat.question_kind()) {
            turn.set_question_kind(kind);
        }
        if refusal.is_none() {
            state.usage.start_turn();
            self.log_the_begin(&turn, length, problem.as_ref());
        }
        self.publish(
            &mut state,
            Some(place),
            "message.start",
            &TurnStart { turn_id: turn.id() },
        );
        let cancel = self.halt.token.child_token();
        state.running = Some(Running {
            admission: place,
            question: before.asked,
            question_uid: MessageUid::random(),
            last_row: past.last_row,
            history,
            is_first,
            unanswered: past.unanswered.filter(|_| !tells_it_itself),
            notes: Notes::default().with_overheard(past.overheard),
            system: None,
            tools: Arc::default(),
            turn,
            cancel: cancel.clone(),
            stopped_by: None,
            stop_notice: None,
            gave_up: None,
            began: Instant::now(),
            heard: tokio::time::Instant::now(),
            last_part: None,
            programs: self
                .programs()
                .iter()
                .map(|one| one.id().to_owned())
                .collect(),
            guide: Guide::with(mem::take(&mut state.later.notes)),
            _slot: slot,
        });
        self.turns_changed.notify_one();
        self.publish_queue(&mut state, Some(place));
        let refusal = refusal.map(|refusal| Stop::Full { refusal, is_finite });
        let stop = refusal.or_else(|| problem.map(|_| Stop::NoHistory));
        Some(stop.map_or(Ok(cancel), Err))
    }

    /// Reads the chat before a question. A program of the API can send the chat with its question.
    fn before(
        &self,
        saved: Result<Vec<StoredMessage>, StorageError>,
        question: &NewMessage,
    ) -> Earlier {
        let chat_app = self.chat_app();
        let chat_app = chat_app.as_deref();
        let api = chat_app.and_then(|chat| chat.api.as_ref());
        let api = api.filter(|_| saved.is_ok());
        let mut own = api.and_then(|api| Some(api.history.as_ref()?.to_vec()));
        let answers_the_last = api.is_some_and(|api| api.question == QuestionFrom::LastOfTheChat);
        let asked = own.as_mut().filter(|_| answers_the_last);
        let asked = asked.and_then(|history| take_same_question(history, question));
        let separates_overheard = chat_app.is_some_and(|chat| chat.separates_overheard);
        let clock = chat_app.and_then(|chat| chat.clock.as_ref());
        let (is_own, now) = (own.is_some(), Timestamp::now());
        let past = saved.map(|saved| match own {
            Some(own) => Past::of_a_program(own, &saved, now),
            None => Past::new(saved, now, separates_overheard, clock),
        });
        let (past, problem) = match past {
            Ok(past) => (past, None),
            Err(problem) => (Past::default(), Some(problem)),
        };
        Earlier {
            past,
            problem,
            asked,
            is_own,
        }
    }

    async fn saved_messages(&self) -> Result<Vec<StoredMessage>, StorageError> {
        let id = self.part();
        let messages = self.storage.read(move |reader| {
            let messages = reader.active_messages(&id)?;
            messages.ok_or(StoreError::NoSession(id))
        });
        messages.await
    }

    /// Logs a turn whose question has `length` characters. `problem`: nobody can read the messages before it.
    fn log_the_begin(&self, turn: &Turn, length: usize, problem: Option<&StorageError>) {
        let (platform, chat) = self.place();
        if self
            .api_turn()
            .is_none_or(|api| api.question != QuestionFrom::TooLate)
        {
            tracing::info!(
                target: "gateway.run",
                parent: None,
                "inbound message: platform={platform} chat={chat} msg_len={length}",
            );
        }
        if let Some(problem) = problem {
            tracing::error!(
                target: "gateway.session",
                parent: None,
                "Transcript read failed for session {}; refusing to treat the conversation as empty: {}",
                self.about.id,
                problem.log_message(),
            );
        } else if let Ok(Route {
            provider, model, ..
        }) = &self.about.route
        {
            tracing::info!(
                target: "agent.turn_context",
                "conversation turn: session={} model={model} provider={provider} platform={} history={}",
                self.about.id,
                if self.is_of_a_chat_app() { &*platform } else { "cli" },
                turn.history()
            );
        }
    }

    /// Takes a place among the turns of all chats.
    async fn take_slot(&self) -> Result<Option<Slot>, String> {
        if self.is_of_a_chat_app() {
            return Ok(None);
        }
        let (platform, chat_id) = self.place();
        let claim = Claim {
            route: self.route(),
            platform,
            chat_id,
            user_id: self.about.gateway.user.clone(),
        };
        self.active.claim(claim).await.map(Some)
    }

    /// Writes the start of a turn into the file, and returns its number. Waits while the file does not take it, until
    /// the gateway stops. The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn claim_turn(&self, place: usize) -> Option<i64> {
        let mode = self.state().admissions[place]
            .message
            .options
            .admission
            .clone();
        match mode {
            TurnAdmission::PreClaimed { generation, .. } => {
                return self.reopen_part().await.then_some(generation);
            }
            TurnAdmission::InternalNoLedger => {
                let generation: i64 = self.state().generation.into();
                return self.reopen_part().await.then_some(generation);
            }
            TurnAdmission::Local => {}
        }
        let (chat, mut pauses) = (&self.about.id, ClaimPauses::default());
        let (input, before) = self.turn_input(place);
        loop {
            let (id, part) = (self.about.saved_id.clone(), self.part());
            let input = input.clone();
            let start = move |store: &mut Store| store.start_turn(&id, &part, &input, before);
            let problem = match self.storage.write(start).await {
                Ok(generation) => return Some(generation),
                Err(problem) => problem,
            };
            let Some(error) = problem.repr().filter(|_| problem.can_pass()) else {
                // Hermes names the check that refused.
                let check = match problem {
                    StorageError::Store(StoreError::LostTurn) => " at _claim_next:1554",
                    _ => "",
                };
                tracing::warn!(
                    target: "gateway.session_authority",
                    parent: None,
                    "Session {chat} paused: {}{check}",
                    problem.log_message(),
                );
                return None;
            };
            if self.drain.is_cancelled() {
                return None;
            }
            let pause = pauses.after(&chat.to_string(), &error, problem.is_disk_full());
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

    /// Reopens the current session part if it was marked ended, without touching `session_admissions`.
    async fn reopen_part(&self) -> bool {
        let part = self.part();
        match self
            .storage
            .write(move |store| store.reopen_session_if_ended(&part))
            .await
        {
            Ok(()) => true,
            Err(problem) => {
                tracing::warn!(
                    target: "gateway.session_authority",
                    parent: None,
                    "Session {} reopen failed: {}",
                    self.about.id,
                    problem.log_message(),
                );
                false
            }
        }
    }

    /// Saves the question before the model gets it.
    async fn save_question(&self) {
        let is_saved = |running: &Running| running.question.is_some();
        if self.state().running.as_ref().is_some_and(is_saved) {
            return;
        }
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
        let with_notes = running.notes.around(for_model.unwrap_or(text));
        let for_model = with_notes.as_deref().or(for_model);
        let chat_app = self.chat_app();
        let inbound = chat_app.as_ref().and_then(|chat| chat.inbound.as_ref());
        let asked = inbound.map_or(
            Asked::ByClient {
                chat: &self.about.id,
                admission: id,
                submission: &message.submission_id,
            },
            Asked::InChatApp,
        );
        let mut question = saved::question(&asked, text, for_model);
        question.message.uid = Some(running.question_uid.clone());
        let kind = chat_app.as_ref().and_then(|chat| chat.question_kind());
        question.message.details.display_kind = kind.map(Into::into);
        let api = chat_app.as_ref().and_then(|chat| chat.api.as_ref());
        if api.is_some_and(|api| api.has_no_text && api.question != QuestionFrom::TooLate) {
            saved::take_text(&mut question);
        }
        Some(question)
    }

    async fn ask(
        self: &Arc<Self>,
        llm: &Arc<LlmClient>,
        route: &Route,
        cancel: &CancellationToken,
    ) -> Stop {
        let mut tools = None;
        let stop = self.ask_with(&mut tools, llm, route, cancel).await;
        if let Some(tools) = tools {
            let edits = tools.failed_edits();
            let note = spawn_blocking(move || edits.footer()).await;
            self.with_turn(|turn| turn.set_failed_edits(note.unwrap_or_default()));
        }
        stop
    }

    /// Asks the model until the answer is complete, and asks again after a problem that can pass.
    async fn ask_with(
        self: &Arc<Self>,
        tools: &mut Option<ToolTurn>,
        llm: &Arc<LlmClient>,
        route: &Route,
        cancel: &CancellationToken,
    ) -> Stop {
        let mut now = Step::Ask;
        loop {
            let is_request = matches!(now, Step::Ask | Step::AskForTheWholeAnswer);
            if is_request {
                self.take_guide().await;
                self.hide_new_keys().await;
            }
            self.set_stage(now);
            let next = if now == Step::RunTools {
                self.run_tools(tools, llm, route, cancel).await
            } else {
                tokio::select! {
                    biased;
                    () = self.is_stopped(cancel) => {
                        self.stop_cause().log();
                        return self.interrupted();
                    }
                    () = self.is_corrected(), if is_request => ControlFlow::Continue(Step::Ask),
                    next = self.step(now, llm, route) => next,
                }
            };
            // A correction and the end of the answer can come together. Then the answer is old.
            if is_request && self.has_correction() {
                self.show_notices();
                if !self.restart_request(route.attempts.get()) {
                    return Stop::TooManyCorrections;
                }
                now = Step::Ask;
                continue;
            }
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
        let is_request = matches!(now, Step::Ask | Step::AskForTheWholeAnswer);
        if let Some(limit) = self.is_out_of_requests().filter(|_| is_request) {
            return ControlFlow::Break(self.sum_up(limit, llm, route).await);
        }
        let next = match now {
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
        };
        self.save_usage(route).await;
        next
    }

    /// Changes the running turn. `None` if no turn runs.
    fn with_turn<T>(&self, change: impl FnOnce(&mut Turn) -> T) -> Option<T> {
        let mut state = self.state();
        let running = state.running.as_mut()?;
        Some(change(&mut running.turn))
    }

    /// When the turn began to wait for the network, and when it gives up.
    pub(super) fn network_wait(&self) -> Option<(SystemTime, SystemTime)> {
        let route = self.about.route.as_ref().ok()?;
        let state = self.state();
        let (waited, left) = state.running.as_ref()?.turn.network_wait(route)?;
        let now = SystemTime::now();
        Some((now.checked_sub(waited)?, now.checked_add(left)?))
    }

    /// Gets the start of all requests of this turn, and saves what the file does not have of it.
    async fn prepare(&self) -> Result<&Route, String> {
        let route = self.about.route.as_ref().map_err(String::clone)?;
        self.read_refusals().await;
        let Some(agent) = &self.about.agent else {
            return Ok(route);
        };
        if self.breaks_off() == Some(BreaksOff::Start) {
            return Ok(route);
        }
        let (part, history, unanswered, reply_surface) = {
            let state = self.state();
            let Some(running) = &state.running else {
                return Ok(route);
            };
            let reply_surface = state.admissions[running.admission]
                .message
                .options
                .surface
                .clone();
            (
                state.part.clone(),
                running.history.clone(),
                running.unanswered,
                reply_surface,
            )
        };
        let saved = if agent.needs_saved_head(&part.id) {
            self.saved_head(part.id.clone()).await
        } else {
            SavedHead::default()
        };
        let id = part.id.clone();
        let gateway = Arc::clone(&self.about.gateway);
        tell_of_window(&route.model, &route.base_url, route.window);
        let (model, provider) = (route.model.clone(), route.provider.clone());
        let (context_length, agent_of_task) = (route.window.tokens, Arc::clone(agent));
        let chat_app = self.chat_app();
        let of_this_turn = tracing::Span::current();
        let head = move || {
            let _of_this_turn = of_this_turn.enter();
            let questions = history.iter().filter(|message| message.role == Role::User);
            let Identity {
                profile_name,
                home,
                shown_home,
                ..
            } = &*gateway;
            let places = Places::of(profile_name, home, shown_home);
            let head = agent_of_task.head(Before {
                part: part.id,
                started_at: part.started_at,
                model: &model,
                provider: &provider,
                context_length,
                questions: questions.map(|message| &*message.content).collect(),
                has_history: !history.is_empty(),
                unanswered,
                saved,
                reply_surface: reply_surface.as_deref(),
                context: chat_app.as_ref().map(|chat| chat.context.as_str()),
                own_prompt: chat_app
                    .as_ref()
                    .and_then(|chat| chat.own_prompt.as_deref()),
            });
            (head, places)
        };
        let head = tokio::task::spawn_blocking(head).await;
        let (head, places) = head.map_err(|problem| problem.to_string())?;
        {
            let mut state = self.state();
            if head.is_changed {
                state.usage = ChatUsage::default();
                state.usage.start_turn();
            }
            if let Some(running) = &mut state.running {
                running.system = Some(head.system);
                running.tools = head.tools;
                running.turn.set_rules(head.rules, places);
                let overheard = running.notes.take_overheard();
                running.notes = head.notes.with_overheard(overheard);
                running.turn.add_notes(&running.notes);
            }
        }
        for warning in &head.warnings {
            self.tell(warning);
        }
        self.save_head(agent, id, head.to_save).await;
        Ok(route)
    }

    /// Reads which fields for older thoughts the servers refused, before the first request of a part of the chat.
    async fn read_refusals(&self) {
        if self.state().refused.fields.is_some() {
            return;
        }
        let part = self.part();
        let read = self.storage.read(move |reader| reader.session(&part));
        let refusals = match read.await {
            Ok(Some(chat)) => match &chat.model_config {
                ModelConfig::Known(config) => config
                    .get(Refusals::NAME)
                    .map(|saved| Refusals::from_json(&saved::to_value(saved))),
                ModelConfig::Damaged => None,
            },
            Ok(None) => None,
            Err(problem) => {
                tracing::debug!(
                    "the refused fields for thoughts were not read: {}",
                    problem.log_message()
                );
                return;
            }
        };
        self.state().refused.fields = Some(refusals.unwrap_or_default());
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
                    "Session DB get_session failed for {part}: {}. Falling back to a fresh system prompt.",
                    problem.log_message(),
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
                "Session DB update_system_prompt failed for session {part}: {}. Subsequent turns will rebuild the \
                 system prompt and miss the prefix cache.",
                problem.log_message(),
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
            self.starts_request();
            let request = llm.answer(route, body, on_part);
            let answered = self.wait(Waits::of(route, true), request).await;
            let Some(answered) = self.answer_in_time(answered) else {
                return ControlFlow::Continue(Step::Ask);
            };
            if self
                .leaves_fields_out(&answered, &mut question, route)
                .await
            {
                continue;
            }
            if self.changes_thinking(&answered, &mut question, &mut refusals, route) {
                continue;
            }
            let knows_usage = question.form == AnswerForm::Stream { with_usage: true };
            if knows_usage && answered.as_ref().is_err_and(LlmError::rejects_usage) {
                self.state().refused.counts_no_tokens = true;
                question.form = AnswerForm::Stream { with_usage: false };
                continue;
            }
            self.save_anchor(&answered, route).await;
            return self.add_answer(answered, &Sent { route, at, size });
        }
    }

    /// Whether the model server refused a field with the thoughts of an older answer. Then this request and the later ones
    /// of the chat do not have it. The line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    ///
    /// Hermes: `_recover_rejected_content` in `agent/turn_recovery.py`.
    async fn leaves_fields_out(
        &self,
        answered: &Result<Answered, LlmError>,
        question: &mut Question,
        route: &Route,
    ) -> bool {
        let Err(problem) = answered else {
            return false;
        };
        let Some(problem) = problem.problem_with_request() else {
            return false;
        };
        let (new, all) = {
            let refusals = &mut self.state().refused.fields;
            let refusals = refusals.get_or_insert_default();
            let Some(new) = refusals.add(problem, &question.messages, question.carriers, route)
            else {
                return false;
            };
            (new, refusals.to_json())
        };
        question.carriers = question.carriers.without(new);
        let part = self.part();
        let save = move |store: &mut Store| {
            let change = JsonObject::from_iter([(Refusals::NAME.into(), Json::from(all))]);
            store.change_model_config(&part, &change)
        };
        if let Err(problem) = self.storage.write(save).await {
            tracing::debug!(
                "the refused fields for thoughts were not saved: {}",
                problem.log_message()
            );
        }
        self.print(&format!(
            "⚠️  {} rejected replayed {} — retrying without it for this model.",
            route.model,
            new.names()
        ));
        true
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
            let refused = &mut self.state().refused;
            let usual = refused.thinking.as_ref().unwrap_or(&route.thinking);
            if question.thinking == Thinking::Off && *usual != Thinking::Off {
                question.thinking = usual.clone();
                refused.needs_thoughts = true;
                *refusals = MOST_REFUSALS;
                None
            } else {
                let (next, line) = question.thinking.after_refusal(problem, &route.model);
                question.thinking = next.clone();
                refused.thinking = Some(next);
                line
            }
        };
        if let Some(line) = line {
            self.print(&line);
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
        let on_part = |part: AnswerPart<'_>| {
            if matches!(part, AnswerPart::Began(_)) || !self.gets_no_stream() {
                self.add_part(part);
            }
        };
        let mut refusals = 0;
        let answered = loop {
            let body = to_body(&question, route)?;
            self.starts_request();
            let request = llm.whole_answer(route, body, on_part);
            let answered = self.wait(Waits::of(route, false), request).await;
            let Some(answered) = self.answer_in_time(answered) else {
                return ControlFlow::Continue(Step::Ask);
            };
            if self
                .leaves_fields_out(&answered, &mut question, route)
                .await
            {
                continue;
            }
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
        let with_usage = !state.refused.counts_no_tokens;
        let is_off_once = state.running.as_mut()?.turn.wants_no_thoughts();
        let route = self.about.route.as_ref().ok();
        let thinking = state.refused.thinking_for(route, is_off_once);
        let carriers = route.map(|route| state.refused.carriers_for(route));
        let carriers = carriers.unwrap_or_default();
        let running = state.running.as_mut()?;
        let now = Instant::now();
        running.heard = tokio::time::Instant::now();
        let calls = running.turn.calls();
        let (messages, max_tokens) = running.turn.ask(now, carriers);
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
        self.does(|| "waiting for provider response (streaming)".to_owned());
        self.show_notices();
        Some(Question {
            system,
            messages,
            tools,
            max_tokens,
            thinking,
            carriers,
            form: AnswerForm::Stream { with_usage },
        })
    }

    fn add_part(&self, part: AnswerPart<'_>) {
        if let AnswerPart::Began(head) = part {
            let mut state = self.state();
            state.served_model.clone_from(&head.model);
            if let Some(limits) = &head.limits {
                state.usage.has_limits(limits.clone());
            }
            return;
        }
        self.does(|| "receiving stream response".to_owned());
        if let Some(running) = &mut self.state().running {
            running.last_part = Some(tokio::time::Instant::now());
        }
        self.change_text(|turn| match part {
            AnswerPart::Text(text) => {
                let new = turn.add_text(text);
                if let Some(thoughts) = turn.take_thoughts_in_text() {
                    self.observe(|| Observed::Thoughts(thoughts));
                }
                new
            }
            AnswerPart::Thoughts(thoughts) => {
                turn.add_thoughts();
                self.observe(|| Observed::Thoughts(thoughts.to_owned()));
                None
            }
            AnswerPart::Call(name) => {
                turn.begin_call(name);
                None
            }
            AnswerPart::Began(_) | AnswerPart::Other => None,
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
            let is_observed = self.observe(|| Observed::Text(text.clone()));
            let message = Some(running.admission);
            let is_shown = self.publish(&mut state, message, "message.delta", &delta);
            // `hermes -z` and `hermes chat -q` show only the whole answer at the end.
            let options = &state.admissions[running.admission].message.options;
            if (is_shown || is_observed) && options.is_finite != Some(true) {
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
        if let Ok(answer) = answered
            && answer.ending == Ending::Finished
            && let State {
                running: Some(running),
                usage,
                ..
            } = &mut *state
        {
            let waited = running.turn.waited(Instant::now());
            usage.add(answer.usage, waited, running.turn.counted_messages().len());
            let place = Some(running.admission);
            if self.is_of_a_chat_app()
                && let Some(text) = answer.thoughts.unseen(&answer.text)
            {
                self.publish(
                    &mut state,
                    place,
                    "reasoning.available",
                    &Now { text: &text },
                );
            }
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
                // A chat app shows each line as a message, so a person would read the failure two times.
                Notice::LastLine(text)
                    if self.chat_app().is_some_and(|chat| !chat.is_automated) =>
                {
                    self.publish(state, place, "agent.print", &Printed { text: &text });
                    self.observe(|| Observed::Status {
                        kind: "lifecycle",
                        text,
                    });
                }
                Notice::Line(text) | Notice::LastLine(text) => {
                    self.publish_line(state, place, &text);
                }
                Notice::Now(text) => {
                    self.publish(state, place, "thinking.delta", &Now { text: &text });
                }
                Notice::Print(text) => {
                    self.publish(state, place, "agent.print", &Printed { text: &text });
                }
                Notice::Text(text) => {
                    let (text, offset) = running.turn.count(text);
                    self.observe(|| Observed::Text(text.clone()));
                    let delta = TextDelta {
                        text: &text,
                        turn_id: running.turn.id(),
                        segment: running.turn.segment(),
                        offset,
                    };
                    self.publish(state, place, "message.delta", &delta);
                }
                Notice::Whole(text) => self.publish_whole(state, running, &text),
            }
        }
    }

    /// Sends a text of the model as a whole, if the clients need it.
    fn publish_whole(&self, state: &mut State, running: &mut Running, text: &str) {
        let api = self.api_turn();
        if api.is_some_and(|api| !api.shows_comments) {
            return;
        }
        if let Some(already_streamed) = running.turn.interim(text) {
            self.observe(|| Observed::Comment {
                text: text.to_owned(),
                already_streamed,
            });
            let whole = WholeText {
                text,
                already_streamed,
                turn_id: running.turn.id(),
                segment: running.turn.segment(),
            };
            self.publish(state, Some(running.admission), "message.interim", &whole);
            running.turn.end_segment();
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
        // `_emit_status_kind` of Hermes prints first. `hermes chat` shows no `status.update`, only what is printed.
        self.publish(state, place, "agent.print", &Printed { text });
        self.observe(|| Observed::Status {
            kind: line.kind,
            text: text.to_owned(),
        });
        self.publish(state, place, "status.update", &line);
    }

    /// Saves how the turn ended, and tells the watchers.
    async fn end_turn(&self, stop: Stop) {
        let (mut end, late, history, joins, stop_notice, gave_up) = {
            let mut state = self.state();
            let Some(mut running) = state.running.take() else {
                return;
            };
            if matches!(stop, Stop::Interrupted) && running.turn.is_asking() {
                running.turn.end_line();
            }
            self.publish_notices(&mut state, &mut running);
            let route = self.about.route.as_ref().ok();
            running.turn.issuer = running.stopped_by.unwrap_or(StopCause::Gateway).issuer();
            let (end, health) = running.turn.end(stop, route, Instant::now());
            state.health = health;
            state.needs_break = running.turn.needs_break();
            let late = self.take_late(&mut state, &mut running, &end);
            let history = running.turn.history();
            let joins = running.turn.joins();
            let gave_up = running.gave_up.take();
            // A turn that waited for the next try has another end in Hermes, without this notice.
            let stop_notice = running
                .stop_notice
                .filter(|_| end.outcome == Outcome::Interrupted && end.exit_reason.is_some())
                .map(|notice| self.notice_to_read(notice));
            // The turn runs until its end is in the file.
            state.running = Some(running);
            (end, late, history, joins, stop_notice, gave_up)
        };
        let goes_on = late.as_ref().is_some_and(Late::is_next);
        let mut saved = if end.has_run() {
            self.save_end(&mut end, goes_on).await
        } else {
            Saved::default()
        };
        if end.has_run() && !end.broke_off() {
            self.save_runtime().await;
            self.save_route().await;
        }
        if self.about.route.is_ok() {
            self.does_nothing().await;
        }
        if let Some(agent) = &self.about.agent {
            agent.forget_turn_files(&self.part());
        }
        saved.note_joined(joins);
        self.refuse_other_model(&mut end);
        end.give_up(gave_up);
        let Some(mut settlement) = self.settlement(end.outcome, stop_notice) else {
            return;
        };
        let (kept, is_hidden, unsaved) = (end.kept, saved.is_hidden, saved.problem);
        let Some(mut ended) = self.ended(end, saved, history, joins == Joins::Question) else {
            return;
        };
        ended.late = late;
        if self.is_observed() {
            settlement.result = self.result_for_file(&ended).await;
        }
        // The next turn is still for the same request.
        let mut pauses = EndPauses::of(&settlement.admission);
        let settled = if goes_on {
            None
        } else {
            Some(self.settle(&settlement, &mut pauses).await)
        };
        let problem = settled.as_ref().and_then(|settled| settled.as_ref().err());
        let pause = problem
            .is_some_and(StorageError::is_disk_full)
            .then(|| pauses.on_full_disk());
        let storage_warning = pause.map(|_| self.explain_full_disk(&ended.saved));
        let unsaved_warning = match unsaved {
            Some(cause) => Some(self.warn_unsaved(cause).await),
            None => None,
        };
        let warning = storage_warning
            .clone()
            .or(unsaved_warning)
            .or_else(|| stop_notice.map(str::to_owned));
        if problem.is_some() {
            ended.unsaved = settlement.result.clone();
        }
        let revision = settled.and_then(Result::ok);
        let place = self.announce_end(ended, (storage_warning, warning), revision);
        let Some(place) = place else {
            return;
        };
        if is_hidden {
            // As in Hermes, the numbers of the chat come from the file again until the next answer.
            self.state().usage = ChatUsage::default();
        }
        if let Some(pause) = pause {
            // The person sees the end now. The next turn waits for the file.
            self.publish_queue(&mut self.state(), Some(place));
            let is_settled = self.settle_when_there_is_space(&settlement, &mut pauses, pause);
            if !is_settled.await {
                return;
            }
        }
        if kept == Kept::Nothing {
            self.start_new().await;
        }
        if pause.is_none() {
            self.publish_queue(&mut self.state(), Some(place));
        }
    }

    /// Gives the chat its next part, which has no messages. The old part keeps its own. The log line is from Hermes
    /// (MIT, see test-kit/HERMES-LICENSE).
    async fn start_new(&self) {
        // The chat app gives its route another chat after the answer, see `chat_apps::chats`.
        if self.is_of_a_chat_app() {
            return;
        }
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
        let route = self.route();
        let (of_file, scope) = (route.clone(), self.scope());
        let reset = move |store: &mut Store| {
            let turns = store.reset_local_session(&id, &part, &next)?;
            store.set_yolo(&of_file, &scope, None)?;
            Ok(turns)
        };
        match self.storage.write(reset).await {
            Ok((generation, revision)) => {
                self.approvals().clear_session(&route);
                let mut state = self.state();
                state.generation = generation.into();
                state.revision = revision.into();
                state.part = Part {
                    id: next_id,
                    started_at: started_at.as_secs_f64(),
                };
                state.kept = None;
                state.usage = ChatUsage::default();
                state.needs_break = false;
                state.refused = Refused::default();
            }
            // The next message is too large again, and then the gateway tries again.
            Err(problem) => {
                tracing::error!(
                    target: "gateway.run",
                    "Auto-resetting session failed: {}",
                    problem.log_message()
                );
            }
        }
    }

    /// The part of the chat that gets the messages now.
    pub(super) fn part(&self) -> SavedId {
        self.state().part.id.clone()
    }

    /// Writes the messages of the turn that the file does not have into it.
    async fn save_end(&self, end: &mut TurnEnd, goes_on: bool) -> Saved {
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
        let saved = if end.had_model() {
            self.save_all(end, goes_on).await
        } else {
            self.close_chat(end).await
        };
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

    /// As in Hermes, the first turn of a program leaves a note of the gateway. A late text goes before the note.
    async fn save_all(&self, end: &mut TurnEnd, goes_on: bool) -> Result<(), StorageError> {
        let is_first = {
            let state = self.state();
            state
                .running
                .as_ref()
                .is_some_and(|running| running.is_first)
        };
        let leaves_note = self.is_of_a_program() && self.leaves_note(is_first, goes_on);
        self.save_new(&mut end.added, &end.after_question).await?;
        if !leaves_note || end.is_too_long() || end.broke_off() {
            return Ok(());
        }
        self.append(saved::first_note()).await
    }

    async fn append(&self, message: ferrmes_types::NewMessage) -> Result<(), StorageError> {
        let id = self.part();
        let append = move |store: &mut Store| store.append(&id, &message);
        self.storage.write(append).await.map(drop)
    }

    /// The end of a turn that had no model. Only a question or a result that waited before it gets a last message.
    async fn close_chat(&self, end: &TurnEnd) -> Result<(), StorageError> {
        let saved = self.saved_messages().await?;
        if saved.is_empty() && self.is_of_a_program() {
            self.append(saved::first_note()).await?;
        }
        let mut waits = saved.iter().rev().filter_map(|row| saved::waits(&row.body));
        if waits.next() == Some(true) {
            self.append(saved::answer(&end.no_answer()).message).await?;
        }
        Ok(())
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

    /// Takes the keys out of the texts of the running turn before the model gets them again.
    async fn hide_new_keys(&self) {
        let Some(mut added) = self.with_turn(|turn| mem::take(turn.unsaved().0)) else {
            return;
        };
        self.hide_keys(&mut added).await;
        self.with_turn(|turn| *turn.unsaved().0 = added);
    }

    /// Takes the keys out of the texts of the model that the file does not have yet.
    async fn hide_keys(&self, added: &mut [Added]) {
        let Some(agent) = &self.about.agent else {
            return;
        };
        for note in added
            .iter_mut()
            .filter_map(|added| added.display_metadata.as_mut())
        {
            agent.hide_keys_in_note(note);
        }
        let said = added.iter_mut().filter(|added| added.is_text_of_model());
        let (messages, said): (Vec<_>, Vec<_>) = said
            .map(|added| {
                let message = &mut added.message;
                let thoughts = message.thoughts.as_deref().cloned();
                let said = (message.content.to_string(), thoughts.unwrap_or_default());
                (message, said)
            })
            .unzip();
        if said.is_empty() {
            return;
        }
        let said = without_keys(agent, said).await;
        for (message, (text, thoughts)) in messages.into_iter().zip(said) {
            message.content = text.into();
            message.stored = Arc::clone(&message.content);
            message.thoughts = message.thoughts.is_some().then(|| thoughts.into());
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
            .filter(|added| added.saved().is_none() && added.life != Life::ThisTurn)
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
                is_of_wrong_call: false,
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
                    "retain_refused_turn_for_display: failed: {}",
                    problem.log_message(),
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
        let notes = running.notes.clone();
        let place = running.admission;
        let NewMessage {
            text,
            text_for_model,
            ..
        } = &state.admissions[place].message;
        let text = text_for_model.as_ref().unwrap_or(text).readable();
        let with_notes = notes.around(text);
        let asked = with_notes.unwrap_or_else(|| text.to_owned()) + &end.after_question;
        chat.push(Message::new(Role::User, &asked));
        chat.extend(end.added.iter().map(Added::in_later_requests));
        state.kept = Some(chat);
    }

    /// Writes what the last answer used into the file, before its tools run. A gateway that stops in a tool then loses
    /// none of the numbers. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn save_usage(&self, route: &Route) {
        let Some(used) = self.with_turn(Turn::take_unsaved_usage).flatten() else {
            return;
        };
        let tokens = wire::Usage::from(used);
        let usage = TurnUsage {
            model: route.model.clone(),
            provider: route.provider.clone(),
            base_url: route.base_url.clone(),
            calls: 1,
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
                "async token accounting: apply failed (session={part}): {}",
                problem.log_message(),
            );
        }
    }

    /// Writes the route of the chat into the file. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn save_route(&self) {
        let (id, part) = (self.about.saved_id.clone(), self.part());
        let route = self.chat_app().map_or_else(
            || SavedRoute::local(&id, &self.about.owner),
            |chat| chat.saved_route(),
        );
        let key = route.session_key.clone().unwrap_or_default();
        let work = move |store: &mut Store| store.set_route(&id, &part, &route);
        if let Err(problem) = self.storage.write(work).await {
            tracing::debug!(
                target: "gateway.session",
                "Gateway session peer record failed for {key}: {}",
                problem.log_message(),
            );
        }
    }

    /// What the chat says about a stop. Nobody can send the message of a program again.
    fn notice_to_read(&self, notice: &'static str) -> &'static str {
        if self.chat_app().is_some_and(|chat| chat.is_automated) {
            AUTOMATION_INTERRUPTED_NOTICE
        } else {
            notice
        }
    }

    fn settlement(
        &self,
        outcome: Outcome,
        stop_notice: Option<&'static str>,
    ) -> Option<Settlement> {
        let state = self.state();
        let running = state.running.as_ref()?;
        let note = |text| (running.last_row, saved::answer(&Added::no_answer(text)));
        let admission = &state.admissions[running.admission];
        Some(Settlement {
            admission: admission.id.clone(),
            outcome: outcome.into(),
            mode: admission.message.options.admission.clone(),
            stop_note: stop_notice.map(note).map(Arc::new),
            result: None,
        })
    }

    /// Writes the end of the turn into the file. Returns the number of turns that ended.
    async fn write_end(&self, settlement: &Settlement) -> Result<i64, StorageError> {
        match &settlement.mode {
            TurnAdmission::Local => {
                let (id, part) = (self.about.saved_id.clone(), self.part());
                let (admission, outcome) = (settlement.admission.to_string(), settlement.outcome);
                let note = settlement.stop_note.clone();
                let work = move |store: &mut Store| {
                    store.end_turn(&id, &part, (&admission, outcome), note.as_deref())
                };
                self.storage.write(work).await
            }
            TurnAdmission::PreClaimed {
                admission_id,
                generation,
            } => {
                let epoch: i64 = self.about.gateway.epoch.into();
                let part = self.part();
                let admission = admission_id.clone();
                let generation = *generation;
                let outcome = settlement.outcome;
                let note = settlement.stop_note.clone();
                let result = settlement.result.clone();
                let current_rev: i64 = self.state().revision.into();
                let work = move |store: &mut Store| {
                    let stop_note = note
                        .as_deref()
                        .map(|(last_row, msg)| (&part, *last_row, msg));
                    match store.settle_session_input(SettleAdmission {
                        epoch,
                        admission_id: &admission,
                        generation,
                        outcome,
                        stop_note,
                        result: result.as_deref(),
                    }) {
                        Ok((_, rev)) => Ok(rev),
                        Err(AdmissionError::Store(err)) => Err(err),
                        Err(err) => {
                            tracing::debug!(
                                target: "gateway.session_settlement_recovery",
                                "Pre-claimed admission {admission} settlement skipped: {err}"
                            );
                            Ok(current_rev)
                        }
                    }
                };
                self.storage.write(work).await
            }
            TurnAdmission::InternalNoLedger => Ok(self.state().revision.into()),
        }
    }

    /// Writes the end of the turn, also with a second and a third try.
    async fn settle(
        &self,
        settlement: &Settlement,
        pauses: &mut EndPauses,
    ) -> Result<i64, StorageError> {
        loop {
            let problem = match self.write_end(settlement).await {
                Ok(revision) => return Ok(revision),
                Err(problem) => problem,
            };
            let Some(pause) = pauses.after(&problem) else {
                return Err(problem);
            };
            tokio::time::sleep(pause).await;
        }
    }

    /// Tells the person what the full disk did to the answer. The texts are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    fn explain_full_disk(&self, saved: &Saved) -> String {
        let home = &self.about.gateway.shown_home;
        if saved.has_the_answer() {
            format!(
                "The disk holding {home} is full, so ferrmes could not record how this turn ended. The reply is in \
                 the session history; ferrmes will record the rest once some disk space is free."
            )
        } else {
            format!(
                "The disk holding {home} is full, so this reply was not saved to the session history. Free some disk \
                 space before you send another message."
            )
        }
    }

    /// Tries to write the end of the turn until the disk has space again, or the gateway stops. Returns whether the file
    /// has the end.
    async fn settle_when_there_is_space(
        &self,
        settlement: &Settlement,
        pauses: &mut EndPauses,
        mut pause: Duration,
    ) -> bool {
        let admission = &settlement.admission;
        let revision = loop {
            tokio::select! {
                () = self.halt.token.cancelled() => {
                    StopCause::Gateway.log();
                    return false;
                }
                () = tokio::time::sleep(pause) => {}
            }
            let problem = match self.write_end(settlement).await {
                Ok(revision) => break revision,
                Err(problem) => problem,
            };
            let Some(longer) = pauses.after_full_disk(&problem) else {
                return false;
            };
            pause = longer;
        };
        let mut state = self.state();
        state.revision = revision.into();
        let mut admissions = state.admissions.iter_mut();
        let ended = admissions.find_map(|known| match &mut known.progress {
            Progress::Ended(_, ended) if known.id == *admission => Some(ended),
            _ => None,
        });
        if let Some(ended) = ended {
            ended.admission_settled = true;
            self.log_delivery(&ended.end.closing_text());
            // A lost answer stays lost.
            if ended.saved.has_the_answer() {
                ended.storage_warning = None;
            }
        }
        true
    }

    /// All that the gateway knows about the end of the running turn.
    fn ended(&self, end: TurnEnd, saved: Saved, history: usize, joined: bool) -> Option<Ended> {
        let state = self.state();
        let place = state.running.as_ref()?.admission;
        let message = &state.admissions[place].message;
        Some(Ended {
            part: state.part.id.clone(),
            question: question_in_result(message, &end, joined),
            messages: saved::in_result(&end.added, Timestamp::now()),
            history,
            usage: state.usage.tokens(),
            storage_warning: None,
            unheard: None,
            late: None,
            admission_settled: false,
            unsaved: None,
            saved,
            end,
        })
    }

    /// The result and the tokens of the turn, without keys.
    async fn result_for_file(&self, ended: &Ended) -> Option<Arc<Json>> {
        let whole = || {
            let result: Value = serde_json::from_str(self.result(ended)?.get())?;
            let mut usage = json!({});
            if ended.end.has_run() && ended.end.had_model() && !ended.end.broke_off() {
                let tokens = wire::Usage::from(ended.end.usage);
                usage = json!({
                    "input_tokens": tokens.prompt_tokens,
                    "output_tokens": tokens.completion_tokens,
                    "total_tokens": tokens.prompt_tokens + tokens.completion_tokens,
                });
                if let Some(Ok(runtime)) = self.api_turn().and_then(|api| api.runtime) {
                    usage["runtime"] = runtime;
                }
            }
            serde_json::Result::Ok(json!({"result": result, "usage": usage}))
        };
        let mut whole = whole().ok()?;
        let agent = self.about.agent.clone();
        let clean = move || {
            if let Some(agent) = agent {
                agent.hide_keys_in_result(&mut whole["result"]);
            }
            Arc::new(Json::from(whole))
        };
        spawn_blocking(clean).await.ok()
    }

    /// Ends the running turn, and returns the place of its message. The warnings are the one for the receipt, and the
    /// one for the last event.
    fn announce_end(
        &self,
        mut ended: Ended,
        (storage_warning, warning): (Option<String>, Option<String>),
        revision: Option<i64>,
    ) -> Option<usize> {
        let mut state = self.state();
        let running = state.running.as_mut()?;
        let (place, began, stop_notice) = (running.admission, running.began, running.stop_notice);
        let rest = running.guide.rest();
        ended.storage_warning = storage_warning;
        ended.admission_settled = revision.is_some();
        let began = self.note_rest(&mut state.later, &mut ended, rest, began);
        let end = &ended.end;
        if let Some(revision) = revision {
            state.revision = revision.into();
        }
        if end.has_run() {
            self.publish_usage(&mut state, place);
        }
        let id = state.admissions[place].id.clone();
        let submission_id = state.admissions[place].message.submission_id.clone();
        let text = end.closing_text();
        if end.had_place() {
            let time = (!state.later.is_open()).then(|| began.elapsed());
            self.log_end(end, stop_notice, time);
        }
        if revision.is_some() {
            self.log_delivery(&text);
        }
        let (outcome, status) = match end.outcome {
            Outcome::Completed => ("completed", "complete"),
            Outcome::Failed => ("failed", "error"),
            Outcome::Interrupted => ("cancelled", "interrupted"),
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
            reasoning: ended.end.last_thoughts(),
            usage: (ended.end.has_run()).then(|| StatusBar::from(&self.usage(&state))),
        };
        // The JSON is ready before the state changes, but a client asks for the result as soon as it sees the last
        // event, so the result comes first.
        let complete = to_raw_value(&complete);
        let generation = state.generation;
        state.admissions[place].progress = Progress::Ended(generation, Box::new(ended));
        // Under the same lock: who sees the end can stop the gateway at once, and then no turn may run any more.
        state.running = None;
        state.ended = Some(Instant::now());
        state.is_claimed = !is_settled;
        // Nobody waits any more, so each question that still shows ends before the clients read the end of the turn.
        self.open_questions(&mut state, Some(place));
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

    /// The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    /// `time`: how long the person waited. `None`: another turn follows before the answer.
    fn log_end(&self, end: &TurnEnd, stop_notice: Option<&'static str>, time: Option<Duration>) {
        let (chat, calls) = (&self.about.id, end.calls);
        let length = end.response.chars().count();
        if let (Some(reason), Ok(route)) = (&end.exit_reason, &self.about.route) {
            tracing::info!(
                target: "agent.conversation_loop",
                "Turn ended: reason={reason} model={} api_calls={calls} response_len={length} session={chat}",
                route.model
            );
        }
        // Hermes has the first words of the notice as the message that ended the turn.
        if let Some((cause, _)) = stop_notice.and_then(|notice| notice.split_once(':')) {
            tracing::info!(
                target: "gateway.run",
                parent: None,
                "Ignoring control interrupt message for session {}: {cause}",
                self.route()
            );
        }
        let Some(time) = time else {
            return;
        };
        let (platform, place) = self.place();
        tracing::info!(
            target: "gateway.run",
            parent: None,
            "response ready: platform={platform} chat={place} session={} time={:.1}s api_calls={calls} \
             response={length} chars",
            self.route(),
            time.as_secs_f64()
        );
    }

    /// Hermes hands the answer over only when the end of the turn is in the file.
    fn log_delivery(&self, text: &str) {
        if self.is_of_a_chat_app() {
            // The bot sends the answer, and it has its own line.
            return;
        }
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
            sequence: admission.sequence,
            status: admission.progress.status(),
            outcome: match &admission.progress {
                Progress::Ended(_, ended) => Some(ended.end.outcome),
                Progress::Discarded(..) => Some(Outcome::Interrupted),
                Progress::Queued | Progress::Started(_) | Progress::Unknown(..) => None,
            },
            authority_epoch: match admission.progress {
                Progress::Unknown(_, epoch) | Progress::Discarded(_, epoch) => epoch,
                _ => self.about.gateway.epoch,
            },
            execution_generation: admission.progress.generation(),
        }
    }

    /// The messages that wait or run, and those of the lost turns.
    fn pending<'a>(&'a self, state: &'a State) -> Vec<PendingMessage<'a>> {
        state
            .admissions
            .iter()
            .enumerate()
            .filter(|(_, admission)| admission.progress.status() != Status::Terminal)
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
            authority_epoch: self.about.gateway.epoch,
            desktop_protocol: wire::PROTOCOL,
            running: state.running.is_some(),
            execution_generation: state.generation,
            revision: state.revision,
        };
        let frame = self.event(state, place, sequence, "session.info", &info);
        self.send_to_watchers(state, frame);
    }

    fn publish_usage(&self, state: &mut State, place: usize) {
        let kind = "session.usage";
        let sequence = next_sequence(state, kind);
        let numbers = self.usage(state);
        let update = UsageUpdate {
            usage: StatusBar::from(&numbers),
            stats: numbers,
        };
        let frame = self.event(state, Some(place), sequence, kind, &update);
        self.send_to_watchers(state, frame);
    }

    /// Sends one event to all watchers. `place` is the message that the event is about. Returns whether
    /// there is a client that shows the parts of an answer.
    fn publish(
        &self,
        state: &mut State,
        place: Option<usize>,
        kind: &'static str,
        payload: &impl Serialize,
    ) -> bool {
        if place.is_some() && self.is_observed() {
            Self::note_progress(state);
        }
        let sequence = next_sequence(state, kind);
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
        let mut watchers = state.watchers.iter();
        watchers.any(|watcher| watcher.outbox.shows_parts())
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
                authority_epoch: self.about.gateway.epoch,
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

    fn usage<'a>(&'a self, state: &'a State) -> SessionUsage<'a> {
        state.usage.snapshot(self.about.route.as_ref().ok())
    }

    fn result(&self, ended: &Ended) -> serde_json::Result<Box<RawValue>> {
        let end = &ended.end;
        if !end.has_run() && end.outcome == Outcome::Completed {
            return to_raw_value(&json!({
                "final_response": end.closing_text(), "messages": [], "_messages_are_turn_suffix": true,
            }));
        }
        if !end.has_run() || end.broke_off() {
            let error = end.error.as_deref().filter(|_| end.broke_off());
            let error = error.map_or_else(|| end.closing_text(), str::to_owned);
            return to_raw_value(&json!({
                "final_response": "", "completed": false, "failed": true, "error": error,
                "messages": [], "_messages_are_turn_suffix": true,
            }));
        }
        let route = self.about.route.as_ref().ok();
        let tokens = wire::Usage::from(ended.usage);
        to_raw_value(&TurnResult {
            final_response: &end.response,
            completed: end.is_complete,
            failed: end.outcome == Outcome::Failed,
            partial: end.is_partial,
            interrupted: end.outcome == Outcome::Interrupted,
            error: end.error.as_deref(),
            failure_reason: end.failure_reason,
            failure_retryable: end.can_retry,
            failure_resets_at: end.resets_at,
            turn_exit_reason: end.exit_reason.as_deref(),
            question: ended.question.as_ref(),
            messages: &ended.messages,
            has_only_the_turn: true,
            history_offset: ended.history,
            persisted_turn: ended.saved.turn.as_ref(),
            storage_warning: ended.storage_warning.as_deref(),
            session_id: ended.part.as_str(),
            model: route.map(|route| route.model.as_str()),
            api_calls: end.calls,
            input_tokens: tokens.input_tokens,
            output_tokens: tokens.output_tokens,
            of_whole_turn: end.exit_reason.is_some().then(|| OfWholeTurn {
                provider: route.map(|route| route.provider.as_str()),
                cache_read_tokens: tokens.cache_read_tokens,
                cache_write_tokens: tokens.cache_write_tokens,
                reasoning_tokens: tokens.reasoning_tokens,
                total_tokens: tokens.total_tokens,
                estimated_cost_usd: 0.0,
                cost_status: "unknown",
                cost_source: "none",
            }),
            pending_steer: ended.late.as_ref().and_then(Late::returned),
        })
    }
}

/// The tokens of the turn. A turn that did not begin has none.
fn usage_of(ended: &Ended) -> serde_json::Result<Box<RawValue>> {
    if ended.end.has_run() {
        to_raw_value(&wire::Usage::from(ended.end.usage))
    } else {
        to_raw_value(&json!({}))
    }
}

/// Takes the question of a turn out of the chat if the chat ends with it, because the turn before did not answer it.
/// Returns its row. Hermes: `_load_turn_history` with `adopt_unanswered_turn` in `agent/session_persistence.py`.
fn take_same_question(
    history: &mut Vec<StoredMessage>,
    asked: &NewMessage,
) -> Option<(MessageId, Arc<str>)> {
    let last = history.last()?;
    let ferrmes_types::Message::User(question) = &last.body else {
        return None;
    };
    let text = saved::text_of(&question.content);
    if text.trim() != asked.text.readable().trim() {
        return None;
    }
    let row = last.id.sqlite_id()?;
    history.pop();
    Some((row, text.into()))
}

/// Makes a pause two times as long, but not shorter or longer than `allowed`.
fn longer(pause: &mut Duration, allowed: &RangeInclusive<Duration>) -> Duration {
    *pause = (*pause * 2).clamp(*allowed.start(), *allowed.end());
    *pause
}

/// The text for a message that the model did not want to answer. It is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const REFUSED_NOTE: &str =
    "This message was refused by the model's safety filter — try a different query.";

fn log_unsaved(problem: &StorageError) {
    tracing::warn!(
        target: "run_agent",
        "Session DB append_message failed: {}",
        problem.log_message()
    );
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
    let shown = end.exit_reason.as_ref().map_or(for_model, |_| text);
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

/// The texts of the model and its thoughts as the chat keeps them. If that fails, they are lost, because one of them can
/// have a key.
async fn without_keys(
    agent: &Arc<ChatAgent>,
    said: Vec<(String, Thoughts)>,
) -> Vec<(String, Thoughts)> {
    let (agent, number) = (Arc::clone(agent), said.len());
    let clean = move || {
        let clean = said.into_iter().map(|(text, mut thoughts)| {
            agent.hide_keys_in(&mut thoughts);
            (agent.without_keys(&text), thoughts)
        });
        clean.collect()
    };
    let clean = spawn_blocking(clean).await;
    clean.unwrap_or_else(|_| vec![Default::default(); number])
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
                    epoch: 1.into(),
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
            Vec::new(),
            Shared {
                storage: Arc::new(storage),
                drain: token,
                halt: Arc::new(Halt::default()),
                turns_changed: Arc::new(Notify::new()),
                active: Arc::new(ActiveSessions::new(home.path(), None)),
            },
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

    #[test]
    fn log_unsaved_logs_hermes_text_for_storage_error_and_preserves_ferrmes_paths() {
        let locked = StorageError::Store(StoreError::WriteLocked {
            waited: Duration::from_secs(15),
        });
        assert_eq!(
            locked.to_string(),
            "database is locked (another ferrmes process held the state.db write lock for over 15s — likely a long \
             maintenance operation such as VACUUM, a large WAL checkpoint, or an older pre-update process; the database \
             itself is healthy)"
        );
        let not_writable = StorageError::Store(StoreError::NotWritable(
            "state.db is not writable: file /tmp/ferrmes-profile/state.db is read-only for this user. \
             ferrmes needs read-write access to open the database. Fix with: chmod u+rw '/tmp/ferrmes-profile/state.db' \
             (files owned by another user may need sudo/chown)."
                .to_owned(),
        ));
        assert!(
            not_writable
                .to_string()
                .contains("ferrmes needs read-write access to open the database.")
        );

        let ((), logged) = crate::gateway::capture_logs(|| {
            log_unsaved(&locked);
            log_unsaved(&not_writable);
        });
        assert!(
            logged.contains(
                "Session DB append_message failed: database is locked (another Hermes process held the state.db write lock for over 15s"
            ),
            "{logged}"
        );
        assert!(
            logged.contains(
                "Session DB append_message failed: state.db is not writable: file /tmp/ferrmes-profile/state.db is read-only for this user. \
                 Hermes needs read-write access to open the database."
            ),
            "{logged}"
        );
        assert!(!logged.contains("another ferrmes process"), "{logged}");
        assert!(
            !logged.contains("ferrmes needs read-write access"),
            "{logged}"
        );
    }
}
