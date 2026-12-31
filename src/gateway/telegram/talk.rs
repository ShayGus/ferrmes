//! What the bot does in each conversation now: the turn that runs, and the messages that wait for the next one.
//!
//! The rules are from `gateway/run_busy.py`, `gateway/run_inbound.py`, `gateway/session_ingress_burst.py` and
//! `gateway/platforms/base.py` of Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::Ordering::Relaxed},
    time::{Duration, SystemTime},
};

use ferrmes_channels::{MessageEvent, MessageKind, RawMessage, RepliedMessage};
use serde_json::Value;
use tokio::time::Instant;
use tracing::warn;

use super::{confirm::Confirm, delivery::recipient};
use crate::gateway::{
    agent::rounds::{repr, to_number},
    session::Session,
};

/// The most messages that wait in one conversation. `ADMISSION_QUEUE_MAX` in `persistence/authority/vocabulary.py`.
pub(super) const MOST_WAITING: usize = 32;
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
    held: Option<Held>,
    /// What came after the messages in `held`, in one of their lanes.
    behind: VecDeque<MessageEvent>,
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

/// What a message gets that comes during a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Waits {
    /// Its own turn, after all others that wait.
    Queued,
    Full,
    /// No turn runs, so nothing would ever take the message from the queue.
    NoTurn,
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
    /// The work is done, and only the answer still goes to the chat.
    is_done: bool,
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
            is_done: false,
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
        !self.has_turn()
            && known_files.is_empty()
            && is_free(&self.confirm)
            && is_free(&self.once)
            && is_free(&self.note)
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
            running.is_done = !goes_on;
            running.session = None;
            running.tool = None;
            running.since = SystemTime::now();
        }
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
        let state = self.state();
        let running = state.running.as_ref().filter(|_| state.is_running())?;
        Some(Doing {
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

    /// Stops the turn for a newer message, which waits. The turn ends soon, and then the messages that wait get theirs.
    pub(super) fn interrupt_with(&self, event: &MessageEvent) -> Waits {
        let (waits, session) = {
            let mut state = self.state();
            let waits = state.wait(event);
            let session = state.running.as_mut().and_then(|running| {
                // The answer of a turn that has worked is not stale.
                running.is_interrupted |= running.session.is_some();
                running.session.clone()
            });
            (waits, session)
        };
        if let Some(session) = session {
            session.stop_turn();
        }
        waits
    }

    /// Stops the turn for good and drops what waits (`/stop` and `/new`). Returns whether a turn ran.
    pub(super) fn stop(&self) -> bool {
        let (running, waiting) = {
            let mut state = self.state();
            state.run.0 += 1;
            state.held = None;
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

    pub(super) fn wait(&self, event: &MessageEvent) -> Waits {
        self.state().wait(event)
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

impl State {
    fn is_running(&self) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| !running.is_done || !self.waiting.is_empty())
    }

    fn wait(&mut self, event: &MessageEvent) -> Waits {
        if self.running.is_none() {
            return Waits::NoTurn;
        }
        if self.waiting.len() >= MOST_WAITING {
            return Waits::Full;
        }
        self.waiting.push_back(event.clone());
        Waits::Queued
    }
}

fn sender(event: &MessageEvent) -> Option<&str> {
    let id = event.user_id.as_deref();
    id.or(event.source.user_id.as_deref())
}

/// The line of messages in which Telegram gives a message to the bot (`_flush_buffered` in
/// `plugins/platforms/telegram/adapter.py`): each one waits until the one before it has its place. `None`: it waits for
/// no other one.
fn lane(event: &MessageEvent) -> Option<String> {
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
    let is_photo = first.kind == MessageKind::Photo;
    let between = if is_photo { "\n\n" } else { "\n" };
    // Two albums can have the same caption.
    let is_known = is_photo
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
    use serde_json::json;

    use super::*;

    fn from(user: &str) -> MessageEvent {
        let mut source = SessionSource::new(Platform::Telegram, "-5");
        source.user_id = Some(user.to_owned());
        source.user_name = Some(format!("name of {user}"));
        let mut event = MessageEvent::new(source, "text", MessageKind::Text, RawMessage::None);
        event.user_id = Some(user.to_owned());
        event
    }

    /// Parity with Hermes, `_release_running_agent_state` in `gateway/run_agent_cache.py`: nothing of a turn that has
    /// worked is left for `/status` and the notices.
    #[test]
    fn a_turn_that_has_worked_shows_nothing_of_its_work() {
        let talk = Talk::default();
        let run = talk.begin(&from("1")).unwrap();
        talk.uses_tool(run, Some("terminal"));
        talk.has_worked(run, false);
        assert!(talk.has_turn() && !talk.is_running());
        assert!(talk.doing().is_none());
        assert_eq!(talk.wait(&from("2")), Waits::Queued);
        let next = talk.doing().unwrap();
        assert_eq!((next.tool, next.is_starting), (None, true));

        let talk = Talk::default();
        let run = talk.begin(&from("1")).unwrap();
        talk.has_worked(run, true);
        assert!(talk.is_running());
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
