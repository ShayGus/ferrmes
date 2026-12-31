//! What the bot does in each conversation now: the turn that runs, and the messages that wait for the next one.
//!
//! The rules are from `gateway/run_busy.py` and `gateway/platforms/base.py` of Hermes (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::Ordering::Relaxed},
    time::{Duration, SystemTime},
};

use ferrmes_channels::{MessageEvent, MessageKind, RawMessage, RepliedMessage};
use tokio::time::Instant;
use tracing::warn;

use super::{confirm::Confirm, delivery::recipient};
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
        if let Some(talk) = talks.get(route) {
            return Arc::clone(talk);
        }
        talks.retain(|_, talk| Arc::strong_count(talk) > 1 || !talk.is_blank());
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
    /// The message that the turn answers, with what the messages that joined it change.
    event: MessageEvent,
    since: SystemTime,
    /// `None` while the chat opens.
    session: Option<Arc<Session>>,
    tool: Option<String>,
    noticed: Option<Instant>,
    is_interrupted: bool,
}

impl Running {
    fn new(event: &MessageEvent) -> Self {
        Self {
            event: event.clone(),
            since: SystemTime::now(),
            session: None,
            tool: None,
            noticed: None,
            is_interrupted: false,
        }
    }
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
    /// The chat of the turn is not open yet.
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
        let known_files = self.known_files.lock();
        let known_files = known_files.unwrap_or_else(PoisonError::into_inner);
        !self.is_running()
            && known_files.is_empty()
            && is_free(&self.confirm)
            && is_free(&self.once)
            && is_free(&self.note)
    }

    pub(super) fn is_running(&self) -> bool {
        self.state().running.is_some()
    }

    pub(super) fn is_current(&self, run: Run) -> bool {
        self.state().run == run
    }

    /// Takes the conversation for a turn. `None`: another turn has it.
    pub(super) fn begin(&self, event: &MessageEvent) -> Option<Run> {
        let mut state = self.state();
        if state.running.is_some() {
            return None;
        }
        state.run.0 += 1;
        state.running = Some(Running::new(event));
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

    /// Ends a turn. The next message that waits gets the conversation at once, so no other turn comes between. A text
    /// that the person gave to the turn too late goes before all others.
    pub(super) fn end(&self, run: Run, unheard: Option<String>) -> Option<(Run, MessageEvent)> {
        let mut state = self.state();
        if state.run != run {
            return None;
        }
        let late = state.running.as_ref().zip(unheard);
        let late = late.map(|(running, text)| carry_over(&running.event, text));
        let Some(next) = late.or_else(|| state.waiting.pop_front()) else {
            state.running = None;
            return None;
        };
        state.run.0 += 1;
        state.running = Some(Running::new(&next));
        Some((state.run, next))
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
        if running.event.user_id.as_deref() == Some("")
            && let Some(app) = running.session.as_ref().and_then(|chat| chat.chat_app())
        {
            app.has_many_actors.store(true, Relaxed);
        }
        if way == Way::Redirect {
            // The answer is now one to this message.
            running.event.reply_anchor_override = recipient(event).reply_to;
        }
        true
    }

    /// The message that this turn answers now. `None`: the turn is over.
    pub(super) fn answered(&self, run: Run) -> Option<MessageEvent> {
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.run == run)?;
        Some(running.event.clone())
    }

    /// Stops the turn for a newer message, which waits. The turn ends soon, and the message runs after it.
    pub(super) fn interrupt_with(&self, route: &str, event: MessageEvent) -> Waits<()> {
        let session = {
            let mut state = self.state();
            state.wait(route, event)?;
            let running = state.running.as_mut();
            running.and_then(|running| {
                running.is_interrupted = true;
                running.session.clone()
            })
        };
        if let Some(session) = session {
            session.stop_turn();
        }
        Ok(())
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
    pub(super) fn wait(&self, route: &str, event: MessageEvent) -> Waits<()> {
        self.state().wait(route, event)
    }

    /// `merge_pending_message_event`: a message of the first seconds belongs to the one before.
    pub(super) fn join_waiting(&self, event: MessageEvent) -> Waits<()> {
        self.state().join_waiting(event)
    }

    /// Adds a message that gets its own turn after all others (`/queue`). Returns how many wait.
    pub(super) fn line_up(&self, event: MessageEvent) -> Waits<usize> {
        let mut state = self.state();
        state.needs_turn(event).map(|event| {
            state.waiting.push_back(event);
            state.waiting.len()
        })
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

/// A message that waits. The error is the message itself: no turn runs, so nothing would ever take it from the queue.
pub(super) type Waits<T> = Result<T, Box<MessageEvent>>;

impl State {
    fn needs_turn(&self, event: MessageEvent) -> Waits<MessageEvent> {
        if self.running.is_some() {
            Ok(event)
        } else {
            Err(Box::new(event))
        }
    }

    fn wait(&mut self, route: &str, event: MessageEvent) -> Waits<()> {
        let event = self.needs_turn(event)?;
        if let Some(first) = self.waiting.front_mut() {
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
                return Ok(());
            }
        }
        if self.waiting.len() >= MOST_WAITING {
            warn!(
                target: RUN,
                "Dropping busy-mode follow-up for session {route} — pending queue at cap ({MOST_WAITING})."
            );
            return Ok(());
        }
        self.waiting.push_back(event);
        Ok(())
    }

    fn join_waiting(&mut self, event: MessageEvent) -> Waits<()> {
        let event = self.needs_turn(event)?;
        let Some(first) = self.waiting.front_mut() else {
            self.waiting.push_back(event);
            return Ok(());
        };
        let is_text = |event: &MessageEvent| event.kind == MessageKind::Text;
        let has_files = !first.attachments.is_empty() || !event.attachments.is_empty();
        if has_files || is_text(first) && is_text(&event) {
            join(first, event);
        } else {
            *first = event;
        }
        Ok(())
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

/// Puts the second message into the first one.
fn join(first: &mut MessageEvent, second: MessageEvent) {
    absorb(first, &second);
    let takes_reply = answered(first).is_none() && answered(&second).is_some();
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
    if takes_reply {
        first.reply_to = second.reply_to;
    }
}

/// The turn of the first message has the text of the second one too (`absorb_turn_input`).
fn absorb(first: &mut MessageEvent, second: &MessageEvent) {
    first.allow_gateway_control &= second.allow_gateway_control;
    let sender = |event: &MessageEvent| {
        let id = event.user_id.clone();
        id.or_else(|| event.source.user_id.clone())
    };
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
fn carry_over(event: &MessageEvent, text: String) -> MessageEvent {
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

    use super::*;

    fn from(user: &str) -> MessageEvent {
        let mut source = SessionSource::new(Platform::Telegram, "-5");
        source.user_id = Some(user.to_owned());
        source.user_name = Some(format!("name of {user}"));
        let mut event = MessageEvent::new(source, "text", MessageKind::Text, RawMessage::None);
        event.user_id = Some(user.to_owned());
        event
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
}
