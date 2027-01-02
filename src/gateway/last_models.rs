//! The last model that the settings named for a chat. A file of the settings that is empty for a moment does not silence
//! the chats then.
//!
//! The rule and its log line are `_recover_or_remember_model` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use tracing::warn;

#[derive(Default)]
pub(super) struct LastModels(Mutex<Known>);

#[derive(Default)]
struct Known {
    of_chat: HashMap<String, String>,
    of_all: Option<String>,
}

impl LastModels {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The model for a chat when the settings name none now. `chat` is its route.
    pub(super) fn recover(&self, chat: &str) -> Option<String> {
        let last = {
            let known = self.known();
            known.of_chat.get(chat).or(known.of_all.as_ref()).cloned()
        }?;
        warn!(
            target: "gateway.run",
            "Empty model resolved for session={chat} — recovering last-known-good model {last} (config read likely \
             returned empty; see #35314)"
        );
        Some(last)
    }

    pub(super) fn note(&self, chat: &str, model: &str) {
        let mut known = self.known();
        known.of_chat.insert(chat.to_owned(), model.to_owned());
        known.of_all = Some(model.to_owned());
    }

    /// The conversation starts new.
    pub(super) fn forget(&self, chat: &str) {
        self.known().of_chat.remove(chat);
    }
}
