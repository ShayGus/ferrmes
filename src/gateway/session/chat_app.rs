//! What a chat of a chat app knows about its last message. A chat of this computer has none of it.

use std::{
    sync::{Arc, PoisonError, atomic::AtomicBool},
    time::Duration,
};

use ferrmes_types::{Route as SavedRoute, Timestamp};
use serde_json::{Map, Value};

use super::{OnTitle, Progress, Session, StopCause};
use crate::gateway::{
    config::Route, ids::SubmissionId, message_times::Clock, turn::Kept, wire::Outcome,
};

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
    /// A program sent the message, so nobody can be asked to send it again.
    pub(in crate::gateway) is_automated: bool,
    /// Who wrote the message. In a group that shares its chat, `user_id` is empty.
    pub(in crate::gateway) actor_id: String,
    pub(in crate::gateway) actor_name: String,
    /// The text of a second person joined the turn.
    pub(in crate::gateway) has_many_actors: Arc<AtomicBool>,
    pub(in crate::gateway) message_id: String,
    /// The sender that began the conversation, as `state.db` has it.
    pub(in crate::gateway) origin: Map<String, Value>,
    /// What the model reads about the place of the chat.
    pub(in crate::gateway) context: String,
    /// The text that this place has instead of the personality.
    pub(in crate::gateway) own_prompt: Option<String>,
    pub(in crate::gateway) inbound: Option<Inbound>,
    /// What the person wrote, before the program adds something. `None`: the message has no text of its own.
    pub(in crate::gateway) words: Option<String>,
    pub(in crate::gateway) on_title: Option<OnTitle>,
    /// The model gets the messages that the bot only overheard as a block before the question, not as questions.
    pub(in crate::gateway) separates_overheard: bool,
    /// Puts the times before the messages of the people. `None`: they come without a time.
    pub(in crate::gateway) clock: Option<Clock>,
}

/// The message of the platform behind a question, as `state.db` has it.
#[derive(Clone, Debug)]
pub(in crate::gateway) struct Inbound {
    /// The id of the platform. A text that ferrmes itself puts into the chat has none.
    pub(in crate::gateway) id: Option<String>,
    /// The name of the question in all chats of all apps.
    pub(in crate::gateway) owner: String,
    pub(in crate::gateway) sent_at: Timestamp,
    /// `None`: the channel does not know.
    pub(in crate::gateway) is_answer_expected: Option<bool>,
}

impl ChatApp {
    pub(super) fn saved_route(&self) -> SavedRoute {
        let text = |name: &str| self.origin.get(name)?.as_str();
        let known = |name: &str| {
            text(name)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        SavedRoute {
            session_key: Some(self.route.clone()),
            user_id: known("user_id"),
            chat_id: known("chat_id"),
            chat_type: known("chat_type"),
            thread_id: known("thread_id"),
            display_name: known("chat_name"),
            origin: self.origin.clone().into(),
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

    /// Stops the turn that runs now. The messages that wait in the chat stay.
    pub(in crate::gateway) fn stop_turn(&self, cause: StopCause) -> bool {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return false;
        };
        running.stop(&self.halt, cause);
        true
    }

    /// Whether the turns of this chat go to this model server.
    pub(in crate::gateway) fn goes_to(&self, route: &Result<Route, String>) -> bool {
        self.about.route == *route
    }

    /// The model server of this chat, or why it has none.
    pub(in crate::gateway) fn server(&self) -> &Result<Route, String> {
        &self.about.route
    }

    /// The folder where the tools of this chat work.
    pub(in crate::gateway) fn folder(&self) -> Option<&str> {
        self.about.cwd.as_deref()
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

/// How a turn ended, for a chat app. It makes its own text of it.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Hermes gives these as separate values, and more than one can be true"
)]
pub(in crate::gateway) struct EndOfTurn {
    pub(in crate::gateway) response: String,
    pub(in crate::gateway) is_failed: bool,
    pub(in crate::gateway) is_interrupted: bool,
    pub(in crate::gateway) is_partial: bool,
    /// Whether the turn began. Without the history of the chat it does not.
    pub(in crate::gateway) has_run: bool,
    /// The chat is too large for the model server, so the next message starts a new one.
    pub(in crate::gateway) is_exhausted: bool,
    pub(in crate::gateway) calls: u64,
    pub(in crate::gateway) error: Option<String>,
    pub(in crate::gateway) failure_reason: Option<&'static str>,
    pub(in crate::gateway) is_unsaved_after_tools: bool,
    /// What the person can do after a turn that did not work.
    pub(in crate::gateway) notice: Option<&'static str>,
    pub(in crate::gateway) thoughts: Option<String>,
    pub(in crate::gateway) model: Option<String>,
    /// The model behind the last answer, if a proxy named one.
    pub(in crate::gateway) served_model: Option<String>,
    /// The size of the last request.
    pub(in crate::gateway) context_tokens: u64,
    pub(in crate::gateway) context_length: Option<u64>,
    /// The next try of the same message can work.
    pub(in crate::gateway) can_retry: bool,
    /// When the limit of the model server ends, in seconds from 1970.
    pub(in crate::gateway) resets_at: Option<f64>,
    /// What the person said to the turn after its last request. It is the next message.
    pub(in crate::gateway) unheard: Option<String>,
    /// Whether the turn's admission was durably settled in `state.db`.
    pub(in crate::gateway) admission_settled: bool,
}

impl Session {
    /// The size of the last request. Zero in a chat without one since it is open, and in one that did nothing for
    /// longer than `longest_idle`.
    pub(in crate::gateway) fn size_of_last_request(&self, longest_idle: Duration) -> u64 {
        let state = self.state();
        if state.running.is_none() && state.ended.is_none_or(|at| at.elapsed() > longest_idle) {
            return 0;
        }
        self.usage(&state).last_prompt_tokens
    }

    /// The end of the turn for this message. `None` until the turn ended.
    pub(in crate::gateway) fn end_of(&self, submission: &SubmissionId) -> Option<EndOfTurn> {
        let model = self.model().map(str::to_owned);
        let route = self.about.route.as_ref().ok();
        let state = self.state();
        let context_tokens = self.usage(&state).last_prompt_tokens;
        let served_model = state.served_model.clone();
        let mut admissions = state.admissions.iter();
        let admission =
            admissions.find(|admission| admission.message.submission_id == *submission)?;
        let Progress::Ended(_, ended) = &admission.progress else {
            return None;
        };
        let end = &ended.end;
        let is_exhausted = end.kept == Kept::Nothing;
        Some(EndOfTurn {
            response: end.response.clone(),
            is_failed: end.outcome == Outcome::Failed,
            is_interrupted: end.outcome == Outcome::Interrupted,
            is_partial: end.is_partial,
            has_run: end.has_run(),
            is_exhausted,
            calls: end.calls,
            error: end.error.clone(),
            failure_reason: end.failure_reason,
            is_unsaved_after_tools: end.is_unsaved_after_tools,
            notice: end.note_for_person(),
            thoughts: end.last_thoughts().map(str::to_owned),
            model,
            served_model,
            context_tokens,
            context_length: route.map(|route| route.window.tokens),
            can_retry: end.can_retry,
            resets_at: end.resets_at,
            unheard: ended.unheard.clone(),
            admission_settled: ended.admission_settled,
        })
    }
}
