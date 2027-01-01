//! What the connector hears about a message that it brought.
//!
//! It keeps the message until the gateway says that it is safe, and sends it again when the connection ends before that.
//! So each message gets one answer: it waits for its turn now, something that runs took it, or it is good for nothing.
//!
//! Ported from `gateway/relay/inbound_admission.py`, `gateway/session_ingress_live_turn.py` and `admit_producer` in
//! `gateway/platforms/webhook_ingress.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_channels::{Admission, MessageEvent};
use indexmap::IndexSet;
use tokio::sync::oneshot;
use tracing::{error, warn};

use super::super::queue::{AdmitOutcome, QueueError, Refusal};

/// So many messages that something took are known (`_CONSUMED_MAX`).
const MOST_KNOWN: usize = 512;

type Name = Vec<Option<String>>;

/// The messages that the connector can bring again, and that no row of the store knows: something that ran took them, or
/// a stop ended them before they were saved.
#[derive(Default)]
pub(in super::super) struct Taken(Mutex<IndexSet<Name>>);

impl Taken {
    fn remember(&self, name: Name) {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.shift_remove(&name);
        known.insert(name);
        if known.len() > MOST_KNOWN {
            known.shift_remove_index(0);
        }
    }

    fn knows(&self, names: &[Name]) -> bool {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        names.iter().any(|name| known.contains(name))
    }
}

/// The names of a message: for itself, and for this state of it. A message without an id has none.
fn names_of(event: &MessageEvent) -> Option<[Name; 2]> {
    if event.message_id.is_empty() {
        return None;
    }
    let source = &event.source;
    let profile = source
        .relay
        .as_ref()
        .and_then(|relay| relay.profile.clone());
    let message = vec![
        profile,
        Some(source.platform.as_str().to_owned()),
        Some(source.chat_id.clone()),
        Some(event.message_id.clone()),
    ];
    let mut state = message.clone();
    state.extend([
        source.thread_id.clone(),
        source.user_id.clone(),
        event.edit_revision.clone(),
    ]);
    Some([message, state])
}

/// The answer that a message still needs. One that is dropped says that the message needs nothing more.
pub(in super::super) struct Receipt {
    answer: Option<oneshot::Sender<Admission>>,
    taken: Arc<Taken>,
    names: Option<[Name; 2]>,
    /// For the log.
    place: String,
}

impl Receipt {
    /// `None`: the message is known, and its answer is already out.
    pub(in super::super) fn new(
        answer: oneshot::Sender<Admission>,
        taken: &Arc<Taken>,
        event: &MessageEvent,
    ) -> Option<Self> {
        let names = names_of(event);
        if names.as_ref().is_some_and(|names| taken.knows(names)) {
            answer.send(Admission::Accepted).ok();
            return None;
        }
        let source = &event.source;
        Some(Self {
            answer: Some(answer),
            taken: Arc::clone(taken),
            names,
            place: format!("{} chat={}", source.platform.as_str(), source.chat_id),
        })
    }

    fn say(&mut self, admission: Admission) {
        if let Some(answer) = self.answer.take() {
            answer.send(admission).ok();
        }
    }

    /// The store has the message, and knows it when it comes again.
    pub(in super::super) fn saved(mut self) {
        self.say(Admission::Accepted);
    }

    /// A stop came before the message was saved.
    pub(in super::super) fn stopped(mut self) {
        if let Some([_, state]) = self.names.take() {
            self.taken.remember(state);
        }
        self.say(Admission::Accepted);
    }

    /// The gateway cannot take the message now. The connector brings it again later.
    pub(in super::super) fn for_later(mut self) {
        error!(target: "gateway.relay.ws_transport", "relay: inbound handler failed; frame left unacknowledged");
        self.say(Admission::Retry);
    }

    /// Nothing waits for the turn of this message. The connector asks again only after a failure that can pass.
    pub(in super::super) fn not_queued(self, outcome: &Result<AdmitOutcome, QueueError>) {
        let reason = match outcome {
            Ok(AdmitOutcome::Refused(Refusal::MediaSize)) => Some("invalid_params"),
            Ok(AdmitOutcome::Refused(Refusal::AlreadyAdmitted)) => Some("admission_conflict"),
            Ok(AdmitOutcome::Refused(Refusal::QueueFull)) => None,
            Ok(_) => return self.saved(),
            Err(problem) => problem.refusal(),
        };
        let Some(reason) = reason else {
            return self.for_later();
        };
        warn!(target: "gateway.relay.adapter", "relay inbound refused ({reason}) for {}; acknowledged, not replayed", self.place);
        self.saved();
    }
}

impl Drop for Receipt {
    fn drop(&mut self) {
        if self.answer.is_none() {
            return;
        }
        if let Some([message, _]) = self.names.take() {
            self.taken.remember(message);
        }
        self.say(Admission::Accepted);
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_channels::{MessageKind, Platform, RawMessage, SessionSource};

    use super::*;

    fn message(revision: Option<&str>) -> MessageEvent {
        let source = SessionSource::new(Platform::Discord, "C1");
        let mut event = MessageEvent::new(source, "Hello", MessageKind::Text, RawMessage::None);
        event.message_id = "m1".to_owned();
        event.edit_revision = revision.map(str::to_owned);
        event
    }

    fn answer(
        taken: &Arc<Taken>,
        event: &MessageEvent,
        end: impl FnOnce(Receipt),
    ) -> (bool, Admission) {
        let (tell, mut told) = oneshot::channel();
        let receipt = Receipt::new(tell, taken, event);
        let is_new = receipt.is_some();
        if let Some(receipt) = receipt {
            end(receipt);
        }
        (is_new, told.try_recv().unwrap())
    }

    #[test]
    fn the_connector_sends_only_a_message_again_that_nothing_has() {
        let taken = Arc::new(Taken::default());
        let refused = |refusal| {
            move |receipt: Receipt| receipt.not_queued(&Ok(AdmitOutcome::Refused(refusal)))
        };
        let full = answer(&taken, &message(None), refused(Refusal::QueueFull));
        assert_eq!(full, (true, Admission::Retry));
        let too_large = answer(&taken, &message(None), refused(Refusal::MediaSize));
        assert_eq!(too_large, (true, Admission::Accepted));
        // The turn that runs took it.
        assert_eq!(
            answer(&taken, &message(None), drop),
            (true, Admission::Accepted)
        );
        assert_eq!(
            answer(&taken, &message(None), drop),
            (false, Admission::Accepted)
        );
        assert_eq!(
            answer(&taken, &message(Some("2")), drop),
            (false, Admission::Accepted)
        );
    }

    #[test]
    fn a_stop_ends_only_the_text_that_it_met() {
        let taken = Arc::new(Taken::default());
        let stopped = answer(&taken, &message(None), Receipt::stopped);
        assert_eq!(stopped, (true, Admission::Accepted));
        assert!(!answer(&taken, &message(None), Receipt::saved).0);
        assert!(answer(&taken, &message(Some("2")), Receipt::saved).0);
    }
}
