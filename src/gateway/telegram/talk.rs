//! What the bot does in each conversation now: the turn that runs, and the messages that wait for the next one.
//!
//! The rules are from `gateway/run_busy.py` and `gateway/platforms/base.py` of Hermes (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

use ferrmes_channels::{MessageEvent, MessageKind, SessionSource};
use tokio::time::Instant;
use tracing::warn;

use super::confirm::Confirm;
use crate::gateway::session::Session;

const RUN: &str = "gateway.run";
/// The most messages that wait in one conversation.
const MOST_WAITING: usize = 32;
/// The time between two notices that a message waits.
const BETWEEN_NOTICES: Duration = Duration::from_secs(30);

/// All conversations by their route.
#[derive(Default)]
pub(super) struct Talks(Mutex<HashMap<String, Arc<Talk>>>);

impl Talks {
    pub(super) fn of(&self, route: &str) -> Arc<Talk> {
        let mut talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(talks.entry(route.to_owned()).or_default())
    }

    /// The conversations with a turn.
    pub(super) fn running(&self) -> Vec<(String, Arc<Talk>)> {
        let talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let running = talks.iter().filter(|(_, talk)| talk.is_running());
        running
            .map(|(route, talk)| (route.clone(), Arc::clone(talk)))
            .collect()
    }
}

/// One conversation.
#[derive(Default)]
pub(super) struct Talk {
    state: Mutex<State>,
    /// The files that the conversation already got.
    pub(super) known_files: Mutex<HashSet<String>>,
    /// The command that waits for a yes.
    pub(super) confirm: Mutex<Option<Confirm>>,
    /// The model of the next turn only (`/model --once`).
    pub(super) once: Mutex<Option<String>>,
    /// What the model must know at its next turn, and the chat does not keep.
    pub(super) note: Mutex<Option<String>>,
    /// A turn holds it while its chat works. After `/stop`, the next turn waits here until the old one let go.
    pub(super) floor: tokio::sync::Mutex<()>,
}

#[derive(Default)]
struct State {
    /// The number of the last turn. A stop raises it, so the work of an old turn sees that its answer is not wanted.
    run: Run,
    running: Option<Running>,
    waiting: VecDeque<MessageEvent>,
}

/// The number of a turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Run(u64);

struct Running {
    since: SystemTime,
    /// `None` while the chat opens.
    session: Option<Arc<Session>>,
    tool: Option<String>,
    noticed: Option<Instant>,
    is_interrupted: bool,
}

impl Running {
    fn new() -> Self {
        Self {
            since: SystemTime::now(),
            session: None,
            tool: None,
            noticed: None,
            is_interrupted: false,
        }
    }
}

/// What a person can read about the turn that runs.
pub(super) struct Doing {
    pub(super) since: SystemTime,
    pub(super) tool: Option<String>,
    /// The chat of the turn is not open yet.
    pub(super) is_starting: bool,
}

impl Talk {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_running(&self) -> bool {
        self.state().running.is_some()
    }

    pub(super) fn is_current(&self, run: Run) -> bool {
        self.state().run == run
    }

    /// Takes the conversation for a turn. `None`: another turn has it.
    pub(super) fn begin(&self) -> Option<Run> {
        let mut state = self.state();
        if state.running.is_some() {
            return None;
        }
        state.run.0 += 1;
        state.running = Some(Running::new());
        Some(state.run)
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

    pub(super) fn uses_tool(&self, run: Run, tool: Option<&str>) {
        let mut state = self.state();
        if state.run == run
            && let Some(running) = &mut state.running
        {
            running.tool = tool.map(str::to_owned);
        }
    }

    pub(super) fn doing(&self) -> Option<Doing> {
        self.state().running.as_ref().map(|running| Doing {
            since: running.since,
            tool: running.tool.clone(),
            is_starting: running.session.is_none(),
        })
    }

    /// The chat of the turn that runs.
    pub(super) fn session(&self) -> Option<Arc<Session>> {
        self.state().running.as_ref()?.session.clone()
    }

    /// Whether the answer of this turn is stale: a newer message stopped it and waits for its own answer.
    pub(super) fn is_overtaken(&self, run: Run) -> bool {
        let state = self.state();
        state.run != run
            || !state.waiting.is_empty()
                && state
                    .running
                    .as_ref()
                    .is_some_and(|running| running.is_interrupted)
    }

    /// Ends a turn. The next message that waits gets the conversation at once, so no other turn comes between.
    pub(super) fn end(&self, run: Run) -> Option<(Run, MessageEvent)> {
        let mut state = self.state();
        if state.run != run {
            return None;
        }
        let Some(next) = state.waiting.pop_front() else {
            state.running = None;
            return None;
        };
        state.run.0 += 1;
        state.running = Some(Running::new());
        Some((state.run, next))
    }

    /// Stops the turn for a newer message. The turn ends soon, and the message runs after it.
    pub(super) fn interrupt(&self) {
        let session = {
            let mut state = self.state();
            let Some(running) = &mut state.running else {
                return;
            };
            running.is_interrupted = true;
            running.session.clone()
        };
        if let Some(session) = session {
            session.stop_turn();
        }
    }

    /// Stops the turn for good and drops what waits (`/stop` and `/new`). Returns whether a turn ran.
    pub(super) fn stop(&self) -> bool {
        let (running, waiting) = {
            let mut state = self.state();
            state.run.0 += 1;
            (state.running.take(), mem::take(&mut state.waiting))
        };
        drop(waiting);
        if let Some(session) = running
            .as_ref()
            .and_then(|running| running.session.as_ref())
        {
            session.stop_turn();
        }
        running.is_some()
    }

    /// `_queue_or_replace_pending_event`: photos come together, each other message gets its own turn.
    pub(super) fn wait(&self, route: &str, event: MessageEvent) {
        let mut state = self.state();
        if let Some(first) = state.waiting.front_mut() {
            let kinds = [first.kind, event.kind];
            let is_burst = kinds.contains(&MessageKind::Photo)
                && kinds
                    .iter()
                    .all(|kind| [MessageKind::Photo, MessageKind::Text].contains(kind));
            if is_burst
                && first.allow_gateway_control == event.allow_gateway_control
                && !answers_another(first, &event)
            {
                join(first, event);
                return;
            }
        }
        if state.waiting.len() >= MOST_WAITING {
            warn!(
                target: RUN,
                "Dropping busy-mode follow-up for session {route} — pending queue at cap ({MOST_WAITING})."
            );
            return;
        }
        state.waiting.push_back(event);
    }

    /// `merge_pending_message_event`: a message of the first seconds belongs to the one before.
    pub(super) fn join_waiting(&self, event: MessageEvent) {
        let mut state = self.state();
        let Some(first) = state.waiting.front_mut() else {
            state.waiting.push_back(event);
            return;
        };
        let is_text = |event: &MessageEvent| event.kind == MessageKind::Text;
        let has_files = !first.attachments.is_empty() || !event.attachments.is_empty();
        if has_files || is_text(first) && is_text(&event) {
            join(first, event);
        } else {
            *first = event;
        }
    }

    /// Adds a message that gets its own turn after all others (`/queue`). Returns how many wait.
    pub(super) fn line_up(&self, event: MessageEvent) -> usize {
        let mut state = self.state();
        state.waiting.push_back(event);
        state.waiting.len()
    }

    pub(super) fn count_waiting(&self) -> usize {
        self.state().waiting.len()
    }

    /// Whether the conversation gets a notice now. It gets one in 30 seconds.
    pub(super) fn may_notice(&self) -> bool {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return false;
        };
        let is_due = running
            .noticed
            .is_none_or(|last| last.elapsed() >= BETWEEN_NOTICES);
        if is_due {
            running.noticed = Some(Instant::now());
        }
        is_due
    }
}

/// Whether both messages answer a message, and not the same one.
fn answers_another(first: &MessageEvent, second: &MessageEvent) -> bool {
    let answered = |event: &MessageEvent| {
        let reply = event.reply_to.as_ref()?;
        reply.message_id.clone().or_else(|| reply.text.clone())
    };
    match (answered(first), answered(second)) {
        (Some(first), Some(second)) => first != second,
        _ => false,
    }
}

/// Puts the second message into the first one.
fn join(first: &mut MessageEvent, second: MessageEvent) {
    let has_files = !first.attachments.is_empty() || !second.attachments.is_empty();
    if !second.text.is_empty() {
        first.text = match (first.text.is_empty(), has_files) {
            (true, _) => second.text,
            // The caption of an album comes with each of its photos.
            (false, true)
                if first
                    .text
                    .split("\n\n")
                    .any(|part| part.trim() == second.text.trim()) =>
            {
                mem::take(&mut first.text)
            }
            (false, true) => format!("{}\n\n{}", first.text, second.text),
            (false, false) => format!("{}\n{}", first.text, second.text),
        };
    }
    let kinds = [first.kind, second.kind];
    if kinds.contains(&MessageKind::Photo) {
        first.kind = MessageKind::Photo;
    } else if first.kind == MessageKind::Text {
        first.kind = second.kind;
    }
    // The marks belong to the files by their place, and a missing one means that nobody knows.
    first
        .media_text_inlined
        .resize(first.attachments.len(), None);
    first.attachments.extend(second.attachments);
    first.media_text_inlined.extend(second.media_text_inlined);
    first.allow_gateway_control &= second.allow_gateway_control;
    let sender =
        |id: &Option<String>, source: &SessionSource| id.clone().or_else(|| source.user_id.clone());
    if sender(&first.user_id, &first.source) != sender(&second.user_id, &second.source) {
        // Nobody asked for all of it, so only an admin can say yes to a command of this turn.
        first.user_id = Some(String::new());
        first.user_name = Some(String::new());
    }
    // An addressed message wins, then an unknown one.
    if first.reply_expected != Some(true) && second.reply_expected != Some(false) {
        first.reply_expected = second.reply_expected;
    }
    if first.reply_to.is_none() {
        first.reply_to = second.reply_to;
    }
}
