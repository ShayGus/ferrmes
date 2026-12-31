//! The text that waits for one connection.
//!
//! A client can read more slowly than a chat produces events. Then the events of the chat wait here,
//! and the turn goes on. When too much waits, the client loses its subscription to this chat and all
//! waiting events of it. One last event tells it to subscribe again. The connection stays open.

use std::{
    collections::HashMap,
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::extract::ws::Utf8Bytes;
use tokio::sync::{Notify, watch};

use super::ids::SessionId;

/// How much of one chat can wait, as in Hermes. What the connection sends now does not count.
const MOST_FRAMES: usize = 16_384;
const MOST_BYTES: usize = 4 * 1024 * 1024;

/// One text frame for the client.
pub(super) struct Frame {
    pub(super) text: Utf8Bytes,
    /// The chat of an event, and the subscription that it was for.
    of_chat: Option<(SessionId, u64)>,
}

impl Frame {
    pub(super) fn is_answer(&self) -> bool {
        self.of_chat.is_none()
    }
}

/// The queue of one connection. Each chat that the client watches has a share of it.
#[derive(Clone, Default)]
pub(super) struct Outbox(Arc<Shared>);

#[derive(Default)]
struct Shared {
    waiting: Mutex<Waiting>,
    arrived: Notify,
    /// How many answers the client did not get yet.
    answers: watch::Sender<usize>,
    hides_parts: bool,
}

#[derive(Default)]
struct Waiting {
    frames: Vec<Frame>,
    chats: HashMap<SessionId, Share>,
    /// The connection sends nothing any more.
    is_closed: bool,
}

/// What waits of one chat.
#[derive(Default)]
struct Share {
    /// The number of the subscription. The frames of an older one are not sent any more.
    subscription: u64,
    frames: usize,
    bytes: usize,
}

impl Waiting {
    /// Starts or ends a subscription. Nothing of the one before is sent any more.
    fn renew(&mut self, chat: &SessionId) -> u64 {
        self.frames
            .retain(|frame| frame.of_chat.as_ref().is_none_or(|(of, _)| of != chat));
        let share = self.chats.entry(chat.clone()).or_default();
        *share = Share {
            subscription: share.subscription + 1,
            ..Share::default()
        };
        share.subscription
    }
}

impl Outbox {
    /// For a client that shows its person only whole answers. A part that only such clients have is not a part that a
    /// person saw.
    pub(super) fn of_whole_answers() -> Self {
        Self(Arc::new(Shared {
            hides_parts: true,
            ..Shared::default()
        }))
    }

    /// Whether a person sees what comes here before it is complete.
    pub(super) fn shows_parts(&self) -> bool {
        !self.0.hides_parts && !self.is_closed()
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.0
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether both are the queue of the same connection.
    pub(super) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Nothing is sent any more. The client keeps its subscriptions until the connection ends. Returns
    /// what waited.
    pub(super) fn close(&self) -> Vec<Frame> {
        let mut waiting = self.waiting();
        waiting.is_closed = true;
        self.0.answers.send_replace(0);
        mem::take(&mut waiting.frames)
    }

    pub(super) fn is_closed(&self) -> bool {
        self.waiting().is_closed
    }

    /// Waits until the client has all answers, or until the queue is closed.
    pub(super) async fn answers_are_sent(&self) {
        let mut answers = self.0.answers.subscribe();
        // The sender is in `self`, so it cannot be gone.
        answers.wait_for(|answers| *answers == 0).await.ok();
    }

    /// The client got one of the answers.
    pub(super) fn answer_is_sent(&self) {
        self.0
            .answers
            .send_modify(|answers| *answers = answers.saturating_sub(1));
    }

    /// Adds the answer to a request. It always finds room, because the next request waits for
    /// [`Self::answers_are_sent`].
    pub(super) fn answer(&self, text: Utf8Bytes) {
        let mut waiting = self.waiting();
        if waiting.is_closed {
            return;
        }
        self.0.answers.send_modify(|answers| *answers += 1);
        waiting.frames.push(Frame {
            text,
            of_chat: None,
        });
        self.0.arrived.notify_one();
    }

    /// The client starts to watch a chat.
    pub(super) fn subscribe(&self, chat: &SessionId) {
        self.waiting().renew(chat);
    }

    /// The client does not watch the chat any more.
    pub(super) fn unsubscribe(&self, chat: &SessionId) {
        self.waiting().renew(chat);
    }

    /// Adds an event of a chat. Returns whether the subscription goes on. If too much waits, it ends,
    /// and the client gets the text of `gap` in place of the waiting events.
    pub(super) fn event(
        &self,
        chat: &SessionId,
        text: Utf8Bytes,
        gap: impl FnOnce() -> Utf8Bytes,
    ) -> bool {
        let mut waiting = self.waiting();
        if waiting.is_closed {
            return true;
        }
        let share = waiting.chats.entry(chat.clone()).or_default();
        let goes_on = share.frames < MOST_FRAMES && share.bytes + text.len() <= MOST_BYTES;
        let (text, subscription) = if goes_on {
            share.frames += 1;
            share.bytes += text.len();
            (text, share.subscription)
        } else {
            tracing::warn!(target: "tui_gateway.transport", "fanout subscriber backlog full; detaching peer");
            (gap(), waiting.renew(chat))
        };
        waiting.frames.push(Frame {
            text,
            of_chat: Some((chat.clone(), subscription)),
        });
        self.0.arrived.notify_one();
        goes_on
    }

    /// Waits until there is something to send, and takes all of it.
    pub(super) async fn take(&self) -> Vec<Frame> {
        loop {
            {
                let mut waiting = self.waiting();
                if !waiting.frames.is_empty() {
                    for share in waiting.chats.values_mut() {
                        (share.frames, share.bytes) = (0, 0);
                    }
                    return mem::take(&mut waiting.frames);
                }
            }
            self.0.arrived.notified().await;
        }
    }

    /// Whether the subscription of a taken frame goes on.
    pub(super) fn is_current(&self, frame: &Frame) -> bool {
        frame.of_chat.as_ref().is_none_or(|(chat, subscription)| {
            self.waiting()
                .chats
                .get(chat)
                .is_some_and(|share| share.subscription == *subscription)
        })
    }
}

#[cfg(test)]
mod tests {
    use futures_util::FutureExt;

    use super::*;

    const GAP: Utf8Bytes = Utf8Bytes::from_static("gap");

    fn chat(name: &str) -> SessionId {
        name.to_owned().into()
    }

    /// The texts that the connection sends when it takes all that waits.
    async fn sent(outbox: &Outbox) -> Vec<String> {
        let frames = outbox.take().await.into_iter();
        let current = frames.filter(|frame| outbox.is_current(frame));
        current.map(|frame| frame.text.to_string()).collect()
    }

    /// The case of `test_overflowed_subscriber_is_detached_and_told_to_resume` in Hermes, with each limit of
    /// `tui_gateway/transport.py`.
    #[tokio::test]
    async fn a_chat_that_fills_the_queue_ends_its_subscription_and_no_other() {
        let letters = |count| Utf8Bytes::from("a".repeat(count));
        for (text, most) in [(letters(1), 16_384), (letters(1024), 4096)] {
            let outbox = Outbox::default();
            let (full, other) = (chat("full"), chat("other"));
            outbox.subscribe(&full);
            outbox.subscribe(&other);
            // What the connection sends now does not count.
            assert!(outbox.event(&full, text.clone(), || GAP));
            let sending = outbox.take().await;
            for _ in 0..most {
                assert!(outbox.event(&full, text.clone(), || GAP));
            }
            assert!(outbox.event(&other, "event".into(), || GAP));
            outbox.answer("answer".into());
            assert!(outbox.is_current(&sending[0]));

            assert!(!outbox.event(&full, text.clone(), || GAP));
            assert!(!outbox.is_current(&sending[0]));
            assert_eq!(sent(&outbox).await, ["event", "answer", "gap"]);

            outbox.subscribe(&full);
            assert!(outbox.event(&full, "again".into(), || GAP));
            assert_eq!(sent(&outbox).await, ["again"]);
        }
    }

    #[tokio::test]
    async fn a_new_subscription_gets_nothing_of_the_old_one() {
        let outbox = Outbox::default();
        let chat = chat("chat");
        outbox.subscribe(&chat);
        outbox.event(&chat, "old".into(), || GAP);
        outbox.unsubscribe(&chat);
        outbox.subscribe(&chat);
        outbox.event(&chat, "new".into(), || GAP);
        assert_eq!(sent(&outbox).await, ["new"]);
    }

    #[tokio::test]
    async fn the_next_request_waits_until_the_client_has_the_answers() {
        let outbox = Outbox::default();
        let is_sent = || outbox.answers_are_sent().now_or_never().is_some();
        assert!(is_sent());
        outbox.answer("a".into());
        outbox.answer("b".into());
        outbox.take().await;
        outbox.answer_is_sent();
        assert!(!is_sent());
        outbox.answer_is_sent();
        assert!(is_sent());
        outbox.answer("c".into());
        assert!(!is_sent());
        outbox.close();
        assert!(is_sent());
    }
}
