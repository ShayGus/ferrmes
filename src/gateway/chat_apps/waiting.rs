//! The messages that wait for their turn, each with the connection that it came through.
//!
//! Ported from `native_waiters`, `_pause` and `pause_notice` in `gateway/session_authority.py` and
//! `gateway/session_ingress.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, hash_map::Entry},
    future::pending,
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_channels::{MessageEvent, ProcessingOutcome};
use tokio::time::Instant;

use super::{connection::Connection, turn::Turns};

/// The pause ends only when a person does something, so a chat that looks dead says so again.
const BETWEEN_PAUSE_NOTICES: Duration = Duration::from_mins(15);

/// A message whose sender gets the answer through the connection that the message came through. When that connection
/// ends, its turn still runs, but nobody gets the answer.
#[derive(Clone)]
pub(super) struct Waiter {
    pub(super) channel: Arc<Connection>,
    pub(super) event: MessageEvent,
    /// No turn ran when the message came, so its sender sees at once that the bot has it.
    pub(super) is_first: bool,
    /// The message has the sign that the bot works on it.
    pub(super) is_marked: bool,
}

impl Waiter {
    pub(super) fn has_ended(&self) -> bool {
        self.channel.waiters.have_ended()
    }

    /// The sender of the message sees no more of its turn.
    pub(super) async fn end(&self) {
        let outcome = if self.is_first {
            ProcessingOutcome::Cancelled
        } else {
            ProcessingOutcome::Failure
        };
        self.channel
            .on_processing_complete(&self.event, outcome, None)
            .await;
    }

    /// Tells the sender that the message has no turn now.
    pub(super) async fn refuse(&self, turns: &Turns, text: Option<String>) {
        let channel = &self.channel;
        if self.is_first && !self.is_marked {
            channel.on_processing_start(&self.event).await;
        }
        let mut outcome = ProcessingOutcome::Success;
        if let Some(text) = text {
            outcome = turns.answer_to(channel, &self.event).send(&text).await;
        }
        if self.is_first {
            channel
                .on_processing_complete(&self.event, outcome, None)
                .await;
        }
    }
}

/// Resolves when the connection ends that the sender waits at. Without a waiter, that never comes.
pub(super) async fn cut(waiter: Option<&Waiter>) {
    match waiter {
        Some(waiter) => waiter.channel.waiters.ended().await,
        None => pending().await,
    }
}

/// The messages of one conversation that wait, by the id of their request.
#[derive(Default)]
pub(super) struct Waiting(Mutex<State>);

#[derive(Default)]
struct State {
    waiters: HashMap<String, Waiter>,
    /// The same messages that came again before their answer, by the id of their request. Each gets the answer too.
    /// The message of the turn that runs has a list also without copies.
    copies: HashMap<String, Vec<Waiter>>,
    /// When the conversation last said that it is paused.
    told: Option<Instant>,
}

impl Waiting {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_empty(&self) -> bool {
        let state = self.state();
        let counts = |told: Instant| told.elapsed() < BETWEEN_PAUSE_NOTICES;
        state.waiters.is_empty() && !state.told.is_some_and(counts)
    }

    /// Returns false if the same message waits already, or has its turn now.
    pub(super) fn add(&self, request: &str, waiter: Waiter) -> bool {
        let mut state = self.state();
        let is_new = !state.waiters.contains_key(request) && !state.copies.contains_key(request);
        if is_new {
            state.waiters.insert(request.to_owned(), waiter);
        }
        is_new
    }

    pub(super) fn take(&self, request: &str) -> Option<Waiter> {
        self.state().waiters.remove(request)
    }

    /// The turn of this message begins. `end` must follow.
    pub(super) fn begin(&self, request: &str) -> Option<Waiter> {
        let mut state = self.state();
        state.copies.entry(request.to_owned()).or_default();
        state.waiters.remove(request)
    }

    /// Nobody gets an answer to this message any more.
    pub(super) fn end(&self, request: &str) -> Vec<Waiter> {
        self.state().copies.remove(request).unwrap_or_default()
    }

    pub(super) fn add_copy(&self, request: &str, waiter: Waiter) {
        let mut state = self.state();
        let copies = state.copies.entry(request.to_owned()).or_default();
        copies.push(waiter);
    }

    /// The last copy of this message waits no longer.
    pub(super) fn drop_copy(&self, request: &str) {
        if let Entry::Occupied(mut copies) = self.state().copies.entry(request.to_owned()) {
            copies.get_mut().pop();
            if copies.get().is_empty() {
                copies.remove();
            }
        }
    }

    /// The copies of this message whose senders still wait, while its turn runs.
    pub(super) fn take_copies(&self, request: &str) -> Vec<Waiter> {
        let mut state = self.state();
        let mut copies = state
            .copies
            .get_mut(request)
            .map_or_else(Vec::new, mem::take);
        copies.retain(|copy| !copy.has_ended());
        copies
    }

    /// The conversation goes on, so its next pause is a new one.
    pub(super) fn goes_on(&self) {
        self.state().told = None;
    }

    /// Nobody waits any more (`/stop` and `/new`).
    pub(super) fn clear(&self) {
        *self.state() = State::default();
    }

    /// Whether the chat reads now that it is paused. Hermes says it once, and again after some time.
    pub(super) fn may_tell(&self) -> bool {
        let now = Instant::now();
        let mut state = self.state();
        let is_due = state
            .told
            .is_none_or(|told| now - told >= BETWEEN_PAUSE_NOTICES);
        if is_due {
            state.told = Some(now);
        }
        is_due
    }

    /// Puts the sign of the bot on each first message that has none, because another turn comes before its own.
    pub(super) async fn mark(&self) {
        let unmarked: Vec<Waiter> = {
            let mut state = self.state();
            let first = state.waiters.values_mut();
            let unmarked =
                first.filter(|waiter| waiter.is_first && !waiter.is_marked && !waiter.has_ended());
            unmarked
                .map(|waiter| {
                    waiter.is_marked = true;
                    waiter.clone()
                })
                .collect()
        };
        for waiter in unmarked {
            waiter.channel.on_processing_start(&waiter.event).await;
        }
    }

    /// The messages whose senders see that the bot works on them, and that came through this connection.
    pub(super) fn marked_by(&self, channel: &Arc<Connection>) -> Vec<Waiter> {
        let state = self.state();
        let marked = state.waiters.values();
        marked
            .filter(|waiter| waiter.is_marked && Arc::ptr_eq(&waiter.channel, channel))
            .cloned()
            .collect()
    }
}
