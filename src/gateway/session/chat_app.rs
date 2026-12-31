//! What a chat of a chat app knows about its last message. A chat of this computer has none of it.

use std::sync::{Arc, PoisonError};

use ferrmes_types::{JsonObject, Route as SavedRoute};

use super::Session;

/// Who wrote the message of this turn, and where.
#[derive(Clone, Debug, Default)]
pub(in crate::gateway) struct ChatApp {
    /// The key of the conversation. The permissions, the log and `state.db` use it.
    pub(in crate::gateway) route: String,
    /// The part of `state.db` that has the route.
    pub(in crate::gateway) scope: String,
    pub(in crate::gateway) platform: String,
    pub(in crate::gateway) chat_type: String,
    pub(in crate::gateway) chat_id: String,
    pub(in crate::gateway) chat_name: String,
    pub(in crate::gateway) thread_id: Option<String>,
    pub(in crate::gateway) user_id: String,
    pub(in crate::gateway) user_name: String,
    pub(in crate::gateway) message_id: String,
    /// The whole origin, as `state.db` has it.
    pub(in crate::gateway) origin: JsonObject,
    /// What the model reads about the place of the chat.
    pub(in crate::gateway) context: String,
}

impl ChatApp {
    pub(super) fn saved_route(&self) -> SavedRoute {
        let known = |text: &String| Some(text.clone()).filter(|text| !text.is_empty());
        SavedRoute {
            session_key: Some(self.route.clone()),
            user_id: known(&self.user_id),
            chat_id: known(&self.chat_id),
            chat_type: known(&self.chat_type),
            thread_id: self.thread_id.clone(),
            display_name: known(&self.chat_name),
            origin: self.origin.clone(),
            transport_profile: None,
        }
    }
}

impl Session {
    /// The next turns are for this message. Without a call, the chat is one of this computer.
    pub(in crate::gateway) fn set_chat_app(&self, chat_app: ChatApp) {
        *self
            .chat_app
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(chat_app));
    }

    pub(in crate::gateway) fn chat_app(&self) -> Option<Arc<ChatApp>> {
        self.chat_app
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(in crate::gateway) fn is_of_a_chat_app(&self) -> bool {
        self.chat_app().is_some()
    }

    /// The platform and the chat, as the log has them.
    pub(super) fn place(&self) -> (String, String) {
        self.chat_app().map_or_else(
            || ("local".to_owned(), self.about.id.to_string()),
            |chat| (chat.platform.clone(), chat.chat_id.clone()),
        )
    }
}
