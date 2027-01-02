//! What the bot does in each conversation now: the turn that runs, and the messages that wait for the next one.
//!
//! The rules are from `gateway/run_busy.py`, `gateway/run_inbound.py`, `gateway/session_ingress_burst.py` and
//! `gateway/platforms/base.py` of Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, VecDeque},
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, SystemTime},
};

use ferrmes_channels::{
    MessageEvent, MessageKind, Platform, RawMessage, RepliedMessage, SessionSource,
};
use serde_json::Value;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use super::{
    confirm::Confirm,
    connection::Connection,
    own_model::Choices,
    registry::Line,
    waiting::{Waiter, Waiting},
};
use crate::gateway::{
    active_sessions::Slot,
    agent::rounds::{repr, to_number},
    dialect::Thinking,
    session::{Session, StopCause, Work},
};

/// The most commands that wait in one conversation (`_BUSY_QUEUE_MAX_PENDING`).
pub(super) const MOST_WAITING: usize = 32;
/// The time between two notices that a message waits.
const BETWEEN_NOTICES: Duration = Duration::from_secs(30);

/// So many turns with a command or a late text can follow a turn (`_MAX_INTERRUPT_DEPTH`). The next one of them goes the
/// way of a new message.
pub(in crate::gateway) const MOST_FOLLOWING: u8 = 3;

/// All conversations by their route.
#[derive(Default)]
pub(super) struct Talks(Mutex<HashMap<String, Arc<Talk>>>);

impl Talks {
    pub(super) fn of(&self, route: &str) -> Arc<Talk> {
        let mut talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(talk) = talks.get(route) {
            return Arc::clone(talk);
        }
        talks.retain(|_, talk| Arc::strong_count(talk) > 1 || !talk.is_blank());
        Arc::clone(talks.entry(route.to_owned()).or_default())
    }

    /// The conversation, if it has something in memory.
    pub(super) fn find(&self, route: &str) -> Option<Arc<Talk>> {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        talks.get(route).cloned()
    }

    /// The conversations with a turn.
    pub(super) fn running(&self) -> Vec<(String, Arc<Talk>)> {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let running = talks.iter().filter(|(_, talk)| talk.is_running());
        running
            .map(|(route, talk)| (route.clone(), Arc::clone(talk)))
            .collect()
    }

    /// True if any conversation currently has a turn in flight (opening, working, or delivering).
    pub(super) fn has_in_flight(&self) -> bool {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        talks.values().any(|talk| talk.has_turn())
    }

    /// How many conversations have a turn whose chat works (`_snapshot_running_agents`).
    pub(super) fn with_a_session(&self) -> usize {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        talks
            .values()
            .filter(|talk| talk.doing().is_some_and(|doing| !doing.is_starting))
            .count()
    }

    /// The messages that came through this connection, wait for their turn and have the sign of the bot.
    pub(super) fn marked_by(&self, channel: &Arc<Connection>) -> Vec<Waiter> {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let marked = talks.values().map(|talk| talk.waiting.marked_by(channel));
        marked.flatten().collect()
    }

    /// The messages that wait for more of the same person, and those behind them, are lost with their connection, as in
    /// Hermes (`cancel_background_tasks`).
    pub(super) fn lose_held(&self) {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for talk in talks.values() {
            talk.lose_held();
        }
    }

    /// The commands of all conversations that no turn took, in their order. As in Hermes, the first one is lost: it
    /// empties its place (`cancel_background_tasks`) before it saves the others.
    pub(super) fn drain_commands(&self) -> Vec<(String, Vec<MessageEvent>)> {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = talks.iter().map(|(route, talk)| {
            let mut state = talk.state();
            state.join_after_answer();
            let Commands { others, .. } = mem::take(&mut state.commands);
            (route.clone(), others.into())
        });
        waiting.collect()
    }

    /// The first command that waits in each conversation is lost with its connection, as in Hermes: the task that takes
    /// it ends too (`cancel_background_tasks`). The others stay.
    pub(super) fn lose_first_commands(&self) {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for talk in talks.values() {
            talk.lose_first_command();
        }
    }
}

/// One conversation.
#[derive(Default)]
pub(super) struct Talk {
    state: Mutex<State>,
    /// The command that waits for a yes.
    pub(super) confirm: Mutex<Option<Confirm>>,
    /// The model that the person chose for this conversation.
    choices: Mutex<Choices>,
    /// How long the model of this conversation thinks (`/reasoning`), until a new chat or a restart.
    pub(super) thinking: Mutex<Option<Thinking>>,
    /// The next turn has another model than the last one. Hermes lets the agent of the last turn go then, so the texts
    /// about the chat show the new model at once.
    pub(super) has_new_model: AtomicBool,
    /// What the model must know at its next turn, and the chat does not keep.
    pub(super) note: Mutex<Option<String>>,
    /// A turn holds it while its chat works. After `/stop`, the next turn waits here until the old one let go.
    pub(super) floor: tokio::sync::Mutex<()>,
    /// The messages that wait for their turn.
    pub(super) waiting: Waiting,
    /// Incremented on `/stop` and `/new` so any in-flight async admission started earlier is fenced.
    admit_epoch: AtomicU64,
    /// Per-conversation FIFO pipeline for async durable admissions so `Desk::work` never blocks on SQLite.
    pub(super) admit_queue:
        Mutex<Option<tokio::sync::mpsc::UnboundedSender<super::desk::PendingAdmit>>>,
}

#[derive(Default)]
struct State {
    /// The number of the last turn. A stop raises it, so the work of an old turn sees that its answer is not wanted.
    run: Run,
    running: Option<Running>,
    commands: Commands,
    after_answer: AfterAnswer,
    held: Option<Held>,
    /// What came after the messages in `held`, in one of their lanes.
    behind: VecDeque<MessageEvent>,
    /// The end of the command that has the conversation without a turn.
    parked: Option<CancellationToken>,
    /// The chat of the last turn was too long, and the messages that waited go before the commands.
    messages_first: bool,
    /// The last notice that a message waits.
    noticed: Option<Instant>,
    /// The turns with a command or a late text since the last one with a message of its own.
    following: u8,
}

/// The commands of a plugin or the settings that came while the conversation was busy, and unknown ones. The next turn
/// takes them before all other messages, as texts for the model.
///
/// As in Hermes, only the first one has a sure place (`_pending_messages`). When no turn takes the others
/// (`queued_events`), they stay until a new message starts one.
#[derive(Default)]
struct Commands {
    first: Option<MessageEvent>,
    others: VecDeque<MessageEvent>,
}

/// The commands of a plugin or the settings that came while an answer was on its way. No turn takes them.
#[derive(Default)]
struct AfterAnswer {
    /// The first one runs when the answer is there.
    commands: Commands,
    /// A notice, or the answer of a command, waits for the answer on its way too. Hermes takes the next message only
    /// after it, so the commands that came since then are new ones later.
    blocks: bool,
    later: VecDeque<MessageEvent>,
}

impl AfterAnswer {
    fn is_empty(&self) -> bool {
        self.commands.is_empty() && self.later.is_empty()
    }
}

impl Commands {
    fn is_empty(&self) -> bool {
        self.first.is_none() && self.others.is_empty()
    }

    fn put(&mut self, event: MessageEvent) {
        if self.first.is_none() {
            self.first = Some(event);
        } else {
            self.others.push_back(event);
        }
    }

    /// Returns false if too many wait. The new one is lost then.
    fn keep(&mut self, event: &MessageEvent) -> bool {
        let count = usize::from(self.first.is_some()) + self.others.len();
        let has_place = count < MOST_WAITING;
        if has_place {
            self.put(event.clone());
        }
        has_place
    }

    /// Puts a text into the first one that waits (`merge_pending_message_event`). Returns false if it finds no place.
    fn join(&mut self, event: &MessageEvent) -> bool {
        let first = self.first.as_mut();
        let Some(first) =
            first.filter(|first| first.kind == MessageKind::Text || !first.attachments.is_empty())
        else {
            return false;
        };
        join(first, event.clone());
        true
    }

    /// The next one after a turn (`_promote_queued_event`).
    fn next(&mut self) -> Option<MessageEvent> {
        let next = self.first.take();
        if next.is_some() {
            self.first = self.others.pop_front();
        }
        next.or_else(|| self.others.pop_front())
    }

    /// The one that `next` gave goes back to its place (`_requeue_event_at_front`).
    fn put_back(&mut self, event: MessageEvent) {
        if let Some(second) = self.first.replace(event) {
            self.others.push_front(second);
        }
    }

    /// The oldest one that no turn took (`_rescue_orphaned_overflow`).
    fn orphan(&mut self) -> Option<MessageEvent> {
        if self.first.is_some() {
            return None;
        }
        let oldest = self.others.pop_front()?;
        self.first = self.others.pop_front();
        Some(oldest)
    }
}

/// Photos, or texts that only wait, which came during a turn. They wait a moment for more of the same person.
struct Held {
    event: MessageEvent,
    lanes: Vec<Option<String>>,
    first: Instant,
    last: Instant,
}

/// How long messages wait for more of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pauses {
    /// After the last message.
    pub(super) short: Duration,
    /// After the first message.
    pub(super) longest: Duration,
}

impl Pauses {
    /// `_busy_text_timing_from_config` in `gateway/run_config_loaders.py`.
    pub(super) fn of(display: &Value) -> Self {
        // Longer than any gateway runs.
        const NEVER: Duration = Duration::from_hours(100 * 365 * 24);
        let read = |name: &str, usual: f64| {
            let value = &display[name];
            let set = (!value.is_null() && value != "").then_some(value);
            let seconds = set.map_or(usual, |value| {
                let seconds = to_number(value).filter(|seconds| *seconds >= 0.0);
                seconds.unwrap_or_else(|| {
                    warn!(
                        target: "gateway.run",
                        "display.{name}={} is not a non-negative number; using {usual:?}",
                        repr(value)
                    );
                    usual
                })
            });
            Duration::try_from_secs_f64(seconds).map_or(NEVER, |pause| pause.min(NEVER))
        };
        Self {
            short: read("busy_text_debounce_seconds", 0.35),
            longest: read("busy_text_hard_cap_seconds", 1.0),
        }
    }
}

impl Held {
    fn ends(&self, pauses: Pauses) -> Instant {
        (self.last + pauses.short).min(self.first + pauses.longest)
    }

    fn blocks(&self, event: &MessageEvent) -> bool {
        let lane = lane(event);
        lane.is_some() && sender(event) == sender(&self.event) && self.lanes.contains(&lane)
    }
}

/// What a command gets that comes during a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Waits {
    /// Its own turn, after the others that wait.
    Queued,
    Full,
    /// No turn runs, so nothing would ever take the command from the queue.
    NoTurn,
}

/// Whether the active turn's work phase finished (so only delivery remains).
#[derive(Clone, Copy, PartialEq, Eq)]
enum WorkPhase {
    Working,
    Delivering,
}

/// Whether a newer queued message interrupted the active turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Interruption {
    None,
    Overtaken,
}

struct Running {
    /// The message that the turn answers, with what the messages that joined it change.
    event: MessageEvent,
    /// The last correction that the turn took.
    correction: Option<MessageEvent>,
    since: SystemTime,
    /// `None` while the chat opens.
    session: Option<Arc<Session>>,
    /// Whether the chat works on the message. Before, a person can already stop the turn, but nothing else can.
    has_begun: bool,
    tool: Option<String>,
    interruption: Interruption,
    /// At least one durable follow-up was admitted while this turn or its delivery ran.
    has_pending_durable: bool,
    /// Set whenever a durable admission commits so the drain worker re-checks SQLite before exiting.
    rescan_queued: bool,
    phase: WorkPhase,
    /// The place among the turns of all chats, from the start of the work to its end.
    slot: Option<Slot>,
}

impl Running {
    fn new(event: &MessageEvent) -> Self {
        Self {
            event: event.clone(),
            correction: None,
            since: SystemTime::now(),
            session: None,
            has_begun: false,
            tool: None,
            interruption: Interruption::None,
            has_pending_durable: false,
            rescan_queued: false,
            phase: WorkPhase::Working,
            slot: None,
        }
    }

    fn idle_drain() -> Self {
        let placeholder = MessageEvent::new(
            SessionSource::new(Platform::Telegram, ""),
            "",
            MessageKind::Text,
            RawMessage::None,
        );
        Self::new(&placeholder)
    }
}

/// The number of a turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Run(u64);

/// What a drain worker does when `session_admissions` has no message for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// A message came in this moment, so it reads the table again.
    Rescan,
    Over,
    /// No turn took the first command that waits, because too many followed each other. The command has the
    /// conversation until `unpark` gives it out.
    Command,
}

/// How a text joins the turn that runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// After the next results of tools.
    Steer,
    /// At once: the model stops and answers again.
    Redirect,
}

/// What a person can read about the turn that runs.
pub(super) struct Doing {
    pub(super) since: SystemTime,
    pub(super) tool: Option<String>,
    /// `None`: the model got nothing yet.
    pub(super) work: Option<Work>,
    /// The chat does not work on the message yet (`_AGENT_PENDING_SENTINEL` in `gateway/run.py`).
    pub(super) is_starting: bool,
}

impl Talk {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether nothing is lost when nobody keeps this conversation.
    fn is_blank(&self) -> bool {
        fn is_free<T>(value: &Mutex<Option<T>>) -> bool {
            value
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        }
        !self.has_turn()
            && is_free(&self.confirm)
            && is_free(&self.thinking)
            && !self.has_new_model.load(Relaxed)
            && is_free(&self.note)
            && self.waiting.is_empty()
            && self.choices().is_empty()
            && !self.is_parked()
            && self.state().commands.is_empty()
            && self.state().after_answer.is_empty()
    }

    /// A new chat has nothing of what the person chose for the old one (`ConversationState.clear`). Of the commands, the
    /// first one stays (`_pending_messages`).
    pub(super) fn start_over(&self) {
        self.forget_choices();
        self.state().commands.others.clear();
    }

    /// A new chat takes the place of one that became too long (`_hmwa_rotate_exhausted_session`). All commands stay.
    /// `has_messages`: messages wait for the new chat.
    pub(super) fn go_on_in_a_new_chat(&self, has_messages: bool) {
        self.forget_choices();
        self.state().messages_first = has_messages;
    }

    fn forget_choices(&self) {
        fn clear<T>(value: &Mutex<Option<T>>) {
            *value.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        clear(&self.note);
        clear(&self.thinking);
        *self.choices() = Choices::default();
    }

    /// Takes back a note whose message does not go to the model. A newer note stays.
    pub(super) fn forget_note(&self, start: &str) {
        let mut note = self.note.lock().unwrap_or_else(PoisonError::into_inner);
        note.take_if(|note| note.starts_with(start));
    }

    pub(super) fn choices(&self) -> MutexGuard<'_, Choices> {
        self.choices.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a command has the conversation without a turn.
    pub(super) fn is_parked(&self) -> bool {
        self.state().parked.is_some()
    }

    /// Gives the conversation to a command, until `unpark`. It ends early with the token. `None`: another command has
    /// the conversation.
    pub(super) fn park(&self) -> Option<CancellationToken> {
        let mut state = self.state();
        if state.parked.is_some() {
            return None;
        }
        let end = CancellationToken::new();
        state.parked = Some(end.clone());
        Some(end)
    }

    /// The command is done. Returns the first one that waits for it, if no turn began beside it.
    ///
    /// `interrupts`: a message stops the turn that runs. As in Hermes (`_hm_busy_interrupt`), the command that waited
    /// does so too, and then no turn answers it.
    pub(super) fn unpark(&self, interrupts: bool) -> Option<MessageEvent> {
        let mut state = self.state();
        state.parked = None;
        let state = &mut *state;
        let first = &mut state.commands.first;
        let Some(running) = &mut state.running else {
            return first.take();
        };
        let session = running.session.as_ref().filter(|_| interrupts)?;
        let event = first.take_if(|event| event.kind != MessageKind::Photo)?;
        running.interruption = Interruption::Overtaken;
        session.stop_turn(StopCause::NewMessage);
        debug!(target: "gateway.run", "PRIORITY interrupt by a command that waited: {}", event.message_id);
        None
    }

    /// Ends the command that has the conversation.
    pub(super) fn stop_command(&self) {
        if let Some(end) = &self.state().parked {
            end.cancel();
        }
    }

    /// Keeps a command until the one that has the conversation is done, or until the answer on its way is there. Returns
    /// false if too many wait.
    pub(super) fn keep(&self, event: &MessageEvent) -> bool {
        let mut state = self.state();
        if state.parked.is_some() {
            state.commands.keep(event)
        } else {
            state.after_answer.commands.keep(event)
        }
    }

    /// A text goes out beside the answer on its way, if there is one. See `AfterAnswer::blocks`.
    pub(super) fn block_later(&self) {
        let mut state = self.state();
        state.after_answer.blocks |= state.is_held_up() && state.parked.is_none();
    }

    /// Keeps a command that Hermes takes only later. Returns false if it takes it now.
    pub(super) fn comes_later(&self, event: &MessageEvent) -> bool {
        let mut state = self.state();
        let AfterAnswer { blocks, later, .. } = &mut state.after_answer;
        if *blocks {
            later.push_back(event.clone());
        }
        *blocks
    }

    /// Whether a command of a plugin or the settings has to wait, and no turn works: another one has the conversation, or
    /// an answer is on its way.
    pub(super) fn is_held_up(&self) -> bool {
        self.state().is_held_up()
    }

    /// Gives the conversation to the first command that waits, if nothing else has it. Returns whether `unpark` and then
    /// `next_behind` have something to give out.
    pub(super) fn hand_over(&self) -> bool {
        self.state().hand_over()
    }

    /// Whether a turn works, or the next one follows at once. Hermes gives the conversation free before it sends the
    /// answer (`_release_running_agent_state`), so a command that comes with the answer finds no turn.
    pub(super) fn is_running(&self) -> bool {
        self.state().is_running()
    }

    /// Whether a turn has the conversation. It has it until its answer is sent, so that answers keep their order.
    pub(super) fn has_turn(&self) -> bool {
        self.state().running.is_some()
    }

    /// The work of the turn is done. What is left is to send its answer, and nothing can reach its chat any more.
    /// `goes_on`: a text that came too late is a turn of its own at once, so the conversation stays busy.
    pub(super) fn has_worked(&self, run: Run, goes_on: bool) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            if goes_on {
                running.phase = WorkPhase::Working;
            } else {
                running.phase = WorkPhase::Delivering;
                running.slot = None;
            }
            running.session = None;
            running.has_begun = false;
            running.tool = None;
            running.since = SystemTime::now();
        }
    }

    /// Whether the turn needs a place among those of all chats. A text that came too late keeps the one of its turn.
    pub(super) fn needs_slot(&self, run: Run) -> bool {
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.run == run);
        running.is_some_and(|running| running.slot.is_none())
    }

    /// Gives the turn its place. A turn that somebody stopped before gives it free at once.
    pub(super) fn take_slot(&self, run: Run, slot: Slot) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            running.slot = Some(slot);
        }
    }

    pub(super) fn is_current(&self, run: Run) -> bool {
        self.state().run == run
    }

    /// Takes the conversation for a single internal turn (such as `resume_pending` auto-resume).
    /// `None`: another turn or drain worker already has it.
    pub(super) fn begin(&self, event: &MessageEvent) -> Option<Run> {
        let mut state = self.state();
        if state.running.is_some() {
            return None;
        }
        state.run.0 += 1;
        state.running = Some(Running::new(event));
        Some(state.run)
    }

    /// Starts a durable FIFO drain worker if none is active, or flags the active drain worker to
    /// re-read `session_admissions` before exiting.
    pub(super) fn wake_or_begin_drain(&self) -> Option<Run> {
        let mut state = self.state();
        if let Some(running) = &mut state.running {
            running.rescan_queued = true;
            running.has_pending_durable = true;
            return None;
        }
        state.run.0 += 1;
        state.running = Some(Running::idle_drain());
        Some(state.run)
    }

    /// Alias for startup/reconnect recovery callers starting a drain worker.
    pub(super) fn begin_drain(&self) -> Option<Run> {
        self.wake_or_begin_drain()
    }

    /// Clears the rescan flag right before reading `session_admissions`.
    pub(super) fn clear_rescan(&self, run: Run) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            running.rescan_queued = false;
        }
    }

    /// Whether `next_behind` has commands to give out when the next turn works.
    pub(super) fn has_later(&self) -> bool {
        !self.state().after_answer.later.is_empty()
    }

    /// Advances the active drain worker to its next claimed or carry-over turn under a fresh `Run`.
    /// Returns `None` if the conversation was stopped or superseded.
    pub(super) fn advance_drain(&self, run: Run, event: &MessageEvent) -> Option<Run> {
        let mut state = self.state();
        if state.run != run {
            return None;
        }
        let rescan = state
            .running
            .as_ref()
            .is_some_and(|running| running.rescan_queued);
        state.run.0 += 1;
        // A text that came too late keeps the place of its turn. After each other turn, the place is free by now.
        let slot = state.running.take().and_then(|running| running.slot);
        let mut next = Running::new(event);
        next.rescan_queued = rescan;
        next.slot = slot;
        state.running = Some(next);
        Some(state.run)
    }

    /// Releases the conversation if no new admission raced in since `clear_rescan`.
    pub(super) fn finish_drain_or_rescan(&self, run: Run) -> Ended {
        let mut state = self.state();
        if state.run != run {
            return Ended::Over;
        }
        if let Some(running) = &mut state.running
            && running.rescan_queued
        {
            running.rescan_queued = false;
            return Ended::Rescan;
        }
        state.running = None;
        if state.hand_over() {
            Ended::Command
        } else {
            Ended::Over
        }
    }

    /// Releases the conversation when the drain worker stops early (for example on gateway shutdown)
    /// without cancelling queued rows in `session_admissions`.
    pub(super) fn finish_drain_aborted(&self, run: Run) {
        let mut state = self.state();
        if state.run == run {
            state.running = None;
        }
    }

    /// The turn has its chat now. Returns false if somebody stopped it before.
    pub(super) fn has_opened(&self, run: Run, session: &Arc<Session>) -> bool {
        let mut state = self.state();
        if state.run != run {
            return false;
        }
        if let Some(running) = &mut state.running {
            running.session = Some(Arc::clone(session));
        }
        true
    }

    /// The chat works on the message of the turn now, so a newer one can stop it.
    pub(super) fn has_begun(&self, run: Run) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            running.has_begun = true;
        }
    }

    pub(super) fn uses_tool(&self, run: Run, tool: Option<&str>) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            running.tool = tool.map(str::to_owned);
        }
    }

    pub(super) fn doing(&self) -> Option<Doing> {
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.is_running())?;
        let session = running.session.as_ref();
        Some(Doing {
            since: running.since,
            tool: running.tool.clone(),
            work: session.and_then(|session| session.work_so_far()),
            is_starting: !running.has_begun,
        })
    }

    /// The chat of the turn that runs.
    pub(super) fn session(&self) -> Option<Arc<Session>> {
        self.state().running.as_ref()?.session.clone()
    }

    /// Whether the answer of this turn is stale: a newer message stopped it and waits for its own answer.
    pub(super) fn is_overtaken(&self, run: Run) -> bool {
        self.stopped_by(run).is_some()
    }

    pub(super) fn stopped_by(&self, run: Run) -> Option<StopCause> {
        let state = self.state();
        if state.run != run {
            return Some(StopCause::Person);
        }
        let running = state.running.as_ref()?;
        let is_overtaken = running.interruption == Interruption::Overtaken;
        (is_overtaken && state.has_waiting()).then_some(StopCause::NewMessage)
    }

    /// The message that the answer of this turn quotes when another turn `follows` at once: the last correction, or
    /// else its own one. `None`: nothing follows.
    pub(super) fn before_another(
        &self,
        run: Run,
        event: &MessageEvent,
        has_unheard: bool,
    ) -> Option<MessageEvent> {
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.run == run)?;
        let has_command = !state.messages_first && !state.commands.is_empty();
        let is_followed = (has_unheard || has_command) && state.following < MOST_FOLLOWING;
        is_followed.then(|| running.correction.as_ref().unwrap_or(event).clone())
    }

    /// What follows a turn at once and is no message of the table: a text that the person gave to the turn too late, or
    /// else the first command that waits. The second value is false when too many followed each other, so that a new
    /// row of turns starts with this one.
    pub(super) fn follows(
        &self,
        run: Run,
        event: &MessageEvent,
        unheard: Option<String>,
        route: &str,
    ) -> Option<(MessageEvent, bool)> {
        let mut state = self.state();
        let is_current = state.run == run;
        let running = state.running.as_ref().filter(|_| is_current);
        let answered = running.map_or(event, |running| &running.event);
        let late = unheard.map(|text| carry_over(answered, text));
        if !is_current {
            return late.map(|late| (late, true));
        }
        let waits_for_messages = mem::take(&mut state.messages_first);
        let mut next = late.or_else(|| {
            let commands = &mut state.commands;
            (!waits_for_messages).then(|| commands.next()).flatten()
        });
        if next.is_some() && state.following < MOST_FOLLOWING {
            state.following += 1;
            return next.map(|next| (next, true));
        }
        state.following = 0;
        state.noticed = None;
        if next.is_some() {
            warn!(
                target: "gateway.run",
                "Interrupt recursion depth {MOST_FOLLOWING} reached for session {route} — queueing message instead of recursing."
            );
            if let Some(command) = next.take_if(|next| Line::of(next).is_some()) {
                state.commands.put_back(command);
            }
        }
        next.map(|next| (next, false))
    }

    /// The oldest command that no turn took, when this message starts a turn. It goes first
    /// (`_hm_rescue_orphaned_fifo`).
    pub(super) fn orphan_before(&self, event: &MessageEvent, route: &str) -> Option<MessageEvent> {
        if Line::of(event).is_some() {
            return None;
        }
        let mut state = self.state();
        let oldest = state.commands.orphan()?;
        warn!(
            target: "gateway.run",
            "Rescued orphaned FIFO overflow event for idle session {route} — it was queued during a busy window but the post-turn drain never promoted it (#99882)"
        );
        let left = state.commands.others.len();
        if left > 0 {
            warn!(
                target: "gateway.run",
                "{left} overflow event(s) still queued for session {route} after rescue staging (will drain via normal promotion)"
            );
        }
        Some(oldest)
    }

    /// Ends an internal turn (such as `resume_pending` auto-resume), or keeps the slot alive and
    /// returns `true` when something `follows` it or durable admissions arrived during the internal
    /// turn, so the caller hands off directly to `Turns::drain` instead of stranding queued rows.
    pub(super) fn end_internal_or_drain(&self, run: Run, follows: bool) -> bool {
        let mut state = self.state();
        if state.run != run {
            return false;
        }
        let running = state.running.as_ref();
        if follows
            || !state.after_answer.is_empty()
            || running.is_some_and(|running| running.rescan_queued || running.has_pending_durable)
        {
            if let Some(running) = &mut state.running {
                running.rescan_queued = false;
                running.has_pending_durable = false;
            }
            return true;
        }
        state.running = None;
        false
    }

    /// Gives a text to the turn that runs (`_fold_into_running_turn`). Returns false if the turn does not take it.
    pub(super) fn give(&self, way: Way, text: &str, event: &MessageEvent) -> bool {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return false;
        };
        let is_taken = running.session.as_ref().is_some_and(|session| match way {
            Way::Steer => session.steer(text),
            Way::Redirect => session.redirect(text),
        });
        if !is_taken {
            return false;
        }
        absorb(&mut running.event, event);
        if matches!(way, Way::Redirect) && event.source.relay.is_some() {
            // The answer belongs to the newer message now (`_redirect_active_turn`). In the other chat apps, it stays
            // below the message that opened the turn, because there Hermes changes only a copy.
            running.event.message_id.clone_from(&event.message_id);
        }
        if way == Way::Redirect {
            running.correction = Some(event.clone());
        }
        if running.event.user_id.as_deref() == Some("")
            && let Some(app) = running.session.as_ref().and_then(|chat| chat.chat_app())
        {
            app.has_many_actors.store(true, Relaxed);
        }
        true
    }

    /// The chat of the turn that has the conversation.
    pub(super) fn chat_of_turn(&self) -> Option<String> {
        let state = self.state();
        Some(state.running.as_ref()?.event.source.chat_id.clone())
    }

    /// The message that this turn answers now. `None`: the turn is over.
    pub(super) fn answered(&self, run: Run) -> Option<MessageEvent> {
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.run == run)?;
        Some(running.event.clone())
    }

    /// Stops the turn for a command, which waits. The turn ends soon, and then the command gets its own.
    pub(super) fn interrupt_with(&self, event: &MessageEvent) -> Waits {
        let (waits, session) = {
            let mut state = self.state();
            let waits = state.wait(event);
            (waits, state.overtake())
        };
        if let Some(session) = session {
            session.stop_turn(StopCause::NewMessage);
        }
        waits
    }

    /// Stops the turn for a newer message already admitted into `session_admissions`.
    pub(super) fn interrupt_running(&self) {
        let session = {
            let mut state = self.state();
            if let Some(running) = &mut state.running {
                running.has_pending_durable = true;
                running.rescan_queued = true;
            }
            state.overtake()
        };
        if let Some(session) = session {
            session.stop_turn(StopCause::NewMessage);
        }
    }

    /// Stops the turn, and nothing takes its place.
    pub(super) fn interrupt_without_a_message(&self) {
        if let Some(session) = self.session() {
            session.stop_turn(StopCause::NewMessage);
        }
    }

    pub(super) fn admit_epoch(&self) -> u64 {
        self.admit_epoch.load(Relaxed)
    }

    /// Stops the turn or the command for good and clears any in-memory burst hold (`/stop` and `/new`). As in Hermes,
    /// the commands after the first one that waits stay. Durable queued rows in `session_admissions` are cancelled by
    /// the caller. Returns whether a turn ran.
    pub(super) fn stop(&self) -> bool {
        self.stop_command();
        self.lose_first_command();
        self.stop_turn()
    }

    fn lose_first_command(&self) {
        let mut state = self.state();
        state.commands.first = None;
        state.after_answer.commands.first = None;
    }

    /// As `stop`, but the command that has the conversation goes on, and the first one that waits for it stays.
    pub(super) fn stop_turn(&self) -> bool {
        self.admit_epoch.fetch_add(1, Relaxed);
        self.waiting.clear();
        let running = {
            let mut state = self.state();
            state.run.0 += 1;
            state.held = None;
            state.messages_first = false;
            state.noticed = None;
            state.following = 0;
            state.running.take()
        };
        if let Some(session) = running
            .as_ref()
            .and_then(|running| running.session.as_ref())
        {
            session.stop_turn(StopCause::Person);
        }
        running.is_some()
    }

    fn lose_held(&self) {
        let mut state = self.state();
        state.held = None;
        state.behind.clear();
    }

    /// Lets a command wait for the end of the turn. With `joins`, it becomes a part of the one that waits already.
    pub(super) fn wait(&self, event: &MessageEvent, joins: bool) -> Waits {
        let mut state = self.state();
        if joins && state.running.is_some() && state.commands.join(event) {
            Waits::Queued
        } else {
            state.wait(event)
        }
    }

    pub(super) fn holds(&self) -> bool {
        self.state().held.is_some()
    }

    /// Whether this message can join those that wait for more (`_can_merge_text_debounce_events`).
    pub(super) fn takes(&self, event: &MessageEvent) -> bool {
        self.state().held.as_ref().is_some_and(|held| {
            event.kind == held.event.kind
                && sender(event).is_some_and(|sender| !sender.is_empty())
                && sender(event) == sender(&held.event)
                && !answers_another(&held.event, event)
                && !held.blocks(event)
        })
    }

    /// Keeps a message until the one before it in its lane has its turn. Returns false if none is before it.
    pub(super) fn keeps_behind(&self, event: &MessageEvent) -> bool {
        let mut state = self.state();
        let is_kept = state.held.as_ref().is_some_and(|held| held.blocks(event));
        if is_kept {
            state.behind.push_back(event.clone());
        }
        is_kept
    }

    /// The first message whose lane is free again.
    pub(super) fn next_behind(&self) -> Option<MessageEvent> {
        let mut state = self.state();
        if !state.is_held_up() {
            let AfterAnswer { blocks, later, .. } = &mut state.after_answer;
            *blocks = false;
            let later = mem::take(later);
            state.behind.extend(later);
        }
        let State { held, behind, .. } = &mut *state;
        let held = held.as_ref();
        let place = behind
            .iter()
            .position(|event| !held.is_some_and(|held| held.blocks(event)))?;
        behind.remove(place)
    }

    /// Lets a message wait for more. Returns whether it is the first one.
    pub(super) fn hold(&self, event: MessageEvent) -> bool {
        let now = Instant::now();
        let mut state = self.state();
        if let Some(held) = &mut state.held {
            held.last = now;
            held.lanes.push(lane(&event));
            join(&mut held.event, event);
            return false;
        }
        state.held = Some(Held {
            lanes: vec![lane(&event)],
            event,
            first: now,
            last: now,
        });
        true
    }

    /// The moment when the messages wait no longer.
    pub(super) fn end_of_hold(&self, pauses: Pauses) -> Option<Instant> {
        self.state().held.as_ref().map(|held| held.ends(pauses))
    }

    pub(super) fn release(&self) -> Option<MessageEvent> {
        self.state().held.take().map(|held| held.event)
    }

    /// Whether the conversation gets a notice now. It gets one in 30 seconds.
    pub(super) fn may_notice(&self) -> bool {
        let mut state = self.state();
        let is_due = state
            .noticed
            .is_none_or(|last| last.elapsed() >= BETWEEN_NOTICES);
        if is_due {
            state.noticed = Some(Instant::now());
        }
        is_due
    }
}

impl State {
    fn hand_over(&mut self) -> bool {
        if self.parked.is_some() || self.running.is_some() {
            return false;
        }
        self.join_after_answer();
        if self.commands.first.is_some() {
            self.parked = Some(CancellationToken::new());
        }
        self.parked.is_some() || !self.after_answer.later.is_empty()
    }

    fn join_after_answer(&mut self) {
        let Commands { first, others } = mem::take(&mut self.after_answer.commands);
        if let Some(command) = first {
            self.commands.put(command);
        }
        self.commands.others.extend(others);
    }

    fn is_held_up(&self) -> bool {
        (self.parked.is_some() || self.running.is_some()) && !self.is_running()
    }

    fn is_running(&self) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| running.phase == WorkPhase::Working || self.has_waiting())
    }

    fn has_waiting(&self) -> bool {
        let running = self.running.as_ref();
        !self.commands.is_empty() || running.is_some_and(|running| running.has_pending_durable)
    }

    /// Marks the turn as stopped by something newer. The caller stops the chat that this returns.
    fn overtake(&mut self) -> Option<Arc<Session>> {
        // The answer of a turn that has worked is not stale, and one that has not begun gets its answer first.
        let running = self.running.as_mut().filter(|running| running.has_begun)?;
        running.interruption = Interruption::Overtaken;
        running.session.clone()
    }

    fn wait(&mut self, event: &MessageEvent) -> Waits {
        if self.running.is_none() {
            Waits::NoTurn
        } else if self.commands.keep(event) {
            Waits::Queued
        } else {
            Waits::Full
        }
    }
}

fn sender(event: &MessageEvent) -> Option<&str> {
    let id = event.user_id.as_deref();
    id.or(event.source.user_id.as_deref())
}

/// The line of messages in which the chat app gives a message to the bot (`_flush_buffered` in
/// `plugins/platforms/telegram/adapter.py`): each one waits until the one before it has its place. `None`: it waits for
/// no other one.
fn lane(event: &MessageEvent) -> Option<String> {
    if event.source.platform != Platform::Telegram {
        return None;
    }
    let field = |name| match &event.raw {
        RawMessage::Json(message) => &message[name],
        _ => &Value::Null,
    };
    match event.kind {
        MessageKind::Photo => {
            let album = field("media_group_id").as_str().unwrap_or_default();
            Some(format!("photo {album}"))
        }
        MessageKind::Text if field("contact").is_null() => Some("text".to_owned()),
        _ => None,
    }
}

/// The message that a message answers, if the model gets its text (`_replies_to_message`).
fn answered(event: &MessageEvent) -> Option<&RepliedMessage> {
    let reply = event.reply_to.as_ref()?;
    let text = reply.text.as_ref()?;
    (!text.is_empty()).then_some(reply)
}

/// Whether both messages answer a message, and not the same one. One turn has room for one of them.
fn answers_another(first: &MessageEvent, second: &MessageEvent) -> bool {
    match (answered(first), answered(second)) {
        (Some(first), Some(second)) => first != second,
        _ => false,
    }
}

/// Puts more messages into the first ones (`merge_pending_message_event`).
fn join(first: &mut MessageEvent, second: MessageEvent) {
    absorb(first, &second);
    let takes_reply = answered(first).is_none() && answered(&second).is_some();
    let has_caption = first.kind == MessageKind::Photo || !first.attachments.is_empty();
    let between = if has_caption { "\n\n" } else { "\n" };
    // Two albums can have the same caption.
    let is_known = has_caption
        && first
            .text
            .split(between)
            .any(|part| part.trim() == second.text.trim());
    if first.text.is_empty() {
        first.text = second.text;
    } else if !second.text.is_empty() && !is_known {
        first.text = format!("{}{between}{}", first.text, second.text);
    }
    // The marks belong to the files by their place, and a missing one means that nobody knows.
    if !second.attachments.is_empty() {
        let (marks, mut more) = (&mut first.media_text_inlined, second.media_text_inlined);
        marks.resize(first.attachments.len(), None);
        more.resize(second.attachments.len(), None);
        marks.append(&mut more);
        first.attachments.extend(second.attachments);
    }
    if takes_reply {
        first.reply_to = second.reply_to;
    }
}

/// The turn of the first message has the text of the second one too (`absorb_turn_input`).
fn absorb(first: &mut MessageEvent, second: &MessageEvent) {
    first.allow_gateway_control &= second.allow_gateway_control;
    if sender(first) != sender(second) {
        // Nobody asked for all of it, so only an admin can say yes to a command of this turn.
        first.user_id = Some(String::new());
        first.user_name = Some(String::new());
    }
    // An addressed message wins, then an unknown one.
    if first.reply_expected != Some(true) && second.reply_expected != Some(false) {
        first.reply_expected = second.reply_expected;
    }
}

/// The next message, from a text that came too late for the turn (`_carry_over_event`). It is never a command.
pub(super) fn carry_over(event: &MessageEvent, text: String) -> MessageEvent {
    let mut next = MessageEvent::new(
        event.source.clone(),
        text,
        MessageKind::Text,
        RawMessage::None,
    );
    next.message_id = String::new();
    next.channel_prompt.clone_from(&event.channel_prompt);
    next.allow_gateway_control = false;
    let actor = if event.user_id.is_some() {
        (event.user_id.clone(), event.user_name.clone())
    } else {
        let source = &event.source;
        (source.user_id.clone(), source.user_name.clone())
    };
    (next.user_id, next.user_name) = actor;
    next
}

#[cfg(test)]
mod tests {
    use ferrmes_channels::{Platform, SessionSource};
    use serde_json::json;

    use super::*;
    use crate::gateway::active_sessions::{ActiveSessions, Claim};

    fn from(user: &str) -> MessageEvent {
        let mut source = SessionSource::new(Platform::Telegram, "-5");
        source.user_id = Some(user.to_owned());
        source.user_name = Some(format!("name of {user}"));
        let mut event = MessageEvent::new(source, "text", MessageKind::Text, RawMessage::None);
        event.user_id = Some(user.to_owned());
        event
    }

    /// Parity with Hermes, `_pause` in `gateway/session_authority.py`: a chat reads once in 15 minutes that it is paused,
    /// also when other chats come in the meantime.
    #[test]
    fn a_paused_chat_is_still_known_when_another_one_comes() {
        let talks = Talks::default();
        assert!(talks.of("paused").waiting.may_tell());
        talks.of("another");
        assert!(!talks.of("paused").waiting.may_tell());
    }

    /// Parity with Hermes, `_release_running_agent_state` in `gateway/run_agent_cache.py`: nothing of a turn that has
    /// worked is left for `/status` and the notices.
    #[test]
    fn a_turn_that_has_worked_shows_nothing_of_its_work() {
        let talk = Talk::default();
        let run = talk.begin(&from("1")).unwrap();
        talk.uses_tool(run, Some("terminal"));
        assert!(talk.doing().unwrap().is_starting);
        talk.has_begun(run);
        assert!(!talk.doing().unwrap().is_starting);
        talk.has_worked(run, false);
        assert!(talk.has_turn() && !talk.is_running());
        assert!(talk.doing().is_none());
        assert!(talk.wake_or_begin_drain().is_none());
        let next = talk.doing().unwrap();
        assert_eq!((next.tool, next.is_starting), (None, true));

        let talk = Talk::default();
        let run = talk.begin(&from("1")).unwrap();
        talk.has_worked(run, true);
        assert!(talk.is_running());
    }

    /// `_release_running_agent_state` in `gateway/run_agent_cache.py` of Hermes gives the place of a turn free when it has
    /// worked. A text that came too late goes on in the same place, so no other chat can take it between the two.
    #[tokio::test]
    async fn a_late_text_keeps_the_place_of_its_turn() {
        let home = tempfile::tempdir().unwrap();
        let active = Arc::new(ActiveSessions::new(home.path(), Some(1)));
        let claim = Claim {
            route: "first".to_owned(),
            platform: "telegram".to_owned(),
            chat_id: "1".to_owned(),
            user_id: "1".to_owned(),
        };
        let talk = Talk::default();
        let run = talk.begin(&from("1")).unwrap();
        assert!(talk.needs_slot(run));
        talk.take_slot(run, active.claim(claim).await.unwrap());

        talk.has_worked(run, true);
        let next = talk.advance_drain(run, &from("1")).unwrap();
        assert!(!talk.needs_slot(next));
        assert!(active.refusal("second").is_some());

        talk.has_worked(next, false);
        assert!(active.refusal("second").is_none());
        let next = talk.advance_drain(next, &from("1")).unwrap();
        assert!(talk.needs_slot(next));
    }

    /// `absorb_turn_input` in `gateway/platforms/event.py` of Hermes: a turn with the texts of two people has no person
    /// who can say yes for it, and an answer that one message needs is needed.
    #[test]
    fn a_turn_with_two_people_has_no_single_actor() {
        let mut turn = from("1");
        turn.reply_expected = Some(false);
        absorb(&mut turn, &from("1"));
        assert_eq!(turn.user_id.as_deref(), Some("1"));
        assert_eq!(turn.reply_expected, None);
        let mut second = from("2");
        second.reply_expected = Some(true);
        absorb(&mut turn, &second);
        assert_eq!(turn.user_id.as_deref(), Some(""));
        assert_eq!(turn.user_name.as_deref(), Some(""));
        assert_eq!(turn.reply_expected, Some(true));
        let next = carry_over(&turn, "late".to_owned());
        assert_eq!(next.user_id.as_deref(), Some(""));
        assert!(!next.allow_gateway_control);
        assert_eq!(next.message_id, "");
    }

    fn photo(user: &str, album: Option<&str>, text: &str) -> MessageEvent {
        let mut event = from(user);
        event.kind = MessageKind::Photo;
        event.raw = RawMessage::Json(json!({ "media_group_id": album }));
        text.clone_into(&mut event.text);
        event
    }

    /// `dispatch_busy_burst` in `gateway/session_ingress_burst.py` of Hermes. Telegram gives the next photo of the same
    /// album, or without an album, only after the first one has its turn.
    #[test]
    fn photos_wait_for_more_of_the_same_person() {
        let answer_to = |id: &str| {
            let mut event = photo("1", Some("c"), "c");
            event.reply_to = Some(RepliedMessage {
                message_id: Some(id.to_owned()),
                text: Some("before".to_owned()),
                ..RepliedMessage::default()
            });
            event
        };
        let talk = Talk::default();
        assert!(!talk.takes(&photo("1", Some("a"), "")));
        assert!(talk.hold(photo("1", Some("a"), "")));
        assert!(!talk.takes(&photo("1", Some("a"), "")));
        assert!(!talk.takes(&photo("2", Some("b"), "")));
        assert!(!talk.takes(&from("1")));
        assert!(talk.takes(&photo("1", None, "")));
        for (album, text) in [("b", "Cats"), ("c", "Cats"), ("d", "More")] {
            assert!(!talk.hold(photo("1", Some(album), text)));
        }
        assert!(!talk.takes(&photo("1", Some("b"), "")));
        assert_eq!(talk.release().unwrap().text, "Cats\n\nMore");
        assert!(talk.release().is_none());

        assert!(talk.hold(answer_to("7")));
        assert!(!talk.takes(&{
            let mut other = answer_to("8");
            other.raw = RawMessage::None;
            other
        }));
        talk.stop();
        assert!(!talk.holds());
    }

    /// `_flush_buffered` in `plugins/platforms/telegram/adapter.py` of Hermes: a text waits until the one before it has
    /// its place. Hermes gives a contact to the conversation past that line, so it joins the text.
    #[test]
    fn a_text_waits_behind_the_one_before_it() {
        let text = |user: &str, text: &str| {
            let mut event = from(user);
            text.clone_into(&mut event.text);
            event
        };
        let next = |talk: &Talk| talk.next_behind().map(|event| event.text);
        let talk = Talk::default();
        assert!(!talk.keeps_behind(&text("1", "One")));
        assert!(talk.hold(text("1", "One")));
        let mut contact = text("1", "Ada");
        contact.raw = RawMessage::Json(json!({"contact": {}}));
        assert!(!talk.keeps_behind(&contact) && talk.takes(&contact));
        assert!(!talk.hold(contact));
        for words in ["Two", "Three"] {
            assert!(talk.keeps_behind(&text("1", words)));
        }
        for other in [text("2", "Other"), photo("1", None, "Look")] {
            assert!(!talk.keeps_behind(&other) && !talk.takes(&other));
        }
        assert_eq!(next(&talk), None);
        assert_eq!(talk.release().unwrap().text, "One\nAda");
        assert!(talk.hold(photo("1", None, "Look")));
        assert_eq!(next(&talk).as_deref(), Some("Two"));
        talk.release();
        assert!(talk.hold(text("1", "Two")));
        assert_eq!(next(&talk), None);
        talk.stop();
        assert_eq!(next(&talk).as_deref(), Some("Three"));
    }

    /// `_busy_text_timing_from_config` and `_arm` of Hermes.
    #[test]
    fn photos_wait_as_long_as_the_settings_say() {
        let of = |display: Value| {
            let pauses = Pauses::of(&display);
            [pauses.short, pauses.longest].map(|pause| pause.as_secs_f64())
        };
        assert_eq!(of(json!({})), [0.35, 1.0]);
        assert_eq!(
            of(json!({"busy_text_debounce_seconds": "0.5", "busy_text_hard_cap_seconds": ""})),
            [0.5, 1.0]
        );
        assert_eq!(
            of(json!({"busy_text_debounce_seconds": -1, "busy_text_hard_cap_seconds": "soon"})),
            [0.35, 1.0]
        );
        let first = Instant::now();
        let second = |number| Duration::from_secs(number);
        let pauses = Pauses {
            short: second(2),
            longest: second(5),
        };
        for (last, end) in [(0, 2), (1, 3), (4, 5)] {
            let held = Held {
                event: photo("1", None, ""),
                lanes: Vec::new(),
                first,
                last: first + second(last),
            };
            assert_eq!(held.ends(pauses), first + second(end));
        }
    }
}
