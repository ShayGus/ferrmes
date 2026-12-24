//! The order of the messages in Matrix. The library starts the work for all messages of one answer of the server at
//! once. A voice message and the message with the name of the bot after it must still find each other. In Python, the
//! first steps of the first message come before all steps of the second one, and here the messages wait for this.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::sync::Notify;

struct Entry {
    /// The number of the call of Python.
    number: u64,
    /// The name that Matrix gave the message.
    id: String,
}

/// The messages on their way, in the order in which they came.
static COMING: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static CHANGED: Notify = Notify::const_new();
/// How long a message waits for the earlier ones. They need this long only when the server does not answer.
const MOST: Duration = Duration::from_secs(5);

fn coming() -> MutexGuard<'static, Vec<Entry>> {
    COMING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A message on its way. It leaves the list at the end of its work, also when a problem ends it.
pub(super) struct Coming(u64);

impl Coming {
    /// `number` is the number of the call, because Rust can start the work for two calls in another order.
    pub(super) fn new(number: u64) -> Self {
        let mut coming = coming();
        let place = coming.partition_point(|entry| entry.number < number);
        let id = String::new();
        coming.insert(place, Entry { number, id });
        Self(number)
    }

    /// The message has this name.
    pub(super) fn is(&self, id: &str) {
        let mut coming = coming();
        if let Some(entry) = coming.iter_mut().find(|entry| entry.number == self.0) {
            id.clone_into(&mut entry.id);
        }
    }
}

impl Drop for Coming {
    fn drop(&mut self) {
        coming().retain(|entry| entry.number != self.0);
        CHANGED.notify_waiters();
    }
}

/// It is clear now what this message is, so the later ones can go on.
pub(super) fn is_clear(id: &str) {
    coming().retain(|entry| entry.id != id);
    CHANGED.notify_waiters();
}

/// Whether an earlier message is not clear yet.
pub(super) fn has_earlier(id: &str) -> bool {
    coming().iter().position(|entry| entry.id == id) > Some(0)
}

/// Waits until it is clear what the earlier messages are.
pub(super) async fn earlier_ones(id: &str) {
    let clear = async {
        loop {
            let change = CHANGED.notified();
            if !has_earlier(id) {
                return;
            }
            change.await;
        }
    };
    if tokio::time::timeout(MOST, clear).await.is_err() {
        tracing::debug!("Matrix: {id} goes on before an earlier message is clear");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_message_waits_for_the_earlier_ones_and_not_for_the_later_ones() {
        let second = Coming::new(2);
        second.is("$second");
        let first = Coming::new(1);
        first.is("$first");
        assert!(!has_earlier("$first"));
        assert!(!has_earlier("$other"));
        assert!(has_earlier("$second"));
        let wait = tokio::spawn(earlier_ones("$second"));
        tokio::task::yield_now().await;
        assert!(!wait.is_finished());
        is_clear("$first");
        wait.await.unwrap();
        drop(second);
        assert!(!has_earlier("$second"));
    }
}
