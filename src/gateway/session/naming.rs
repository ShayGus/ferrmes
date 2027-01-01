//! When a chat of a chat app gets its title.
//!
//! Hermes: `_maybe_title_session_at_turn_start` in `agent/turn_context.py` (MIT, see test-kit/HERMES-LICENSE).

use std::{
    fmt,
    sync::{Arc, atomic::Ordering::Relaxed},
};

use tracing::Instrument as _;

use super::{ChatApp, Session};
use crate::gateway::{
    config::Route,
    llm::{LlmClient, Role},
    text::strip,
    titles::{Next, Titler},
};

/// Tells the chat app the title that the model found, with the part of the chat that has it.
#[derive(Clone)]
pub(in crate::gateway) struct OnTitle(
    pub(in crate::gateway) Arc<dyn Fn(String, String) + Send + Sync>,
);

impl fmt::Debug for OnTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OnTitle(..)")
    }
}

/// A question for a title that waits for the end of the turn.
pub(super) struct Naming {
    titler: Titler,
    chat: Arc<ChatApp>,
}

impl Session {
    /// The person chose `model` during the turn. It counts from the next one.
    pub(in crate::gateway) fn leave_server(&self, model: &str) {
        self.is_leaving.store(self.model() != Some(model), Relaxed);
    }

    /// Gives a chat of a chat app the title that needs no model.
    pub(super) async fn begin_naming(
        self: &Arc<Self>,
        llm: &Arc<LlmClient>,
        route: &Route,
    ) -> Option<Naming> {
        let chat = self.chat_app()?;
        self.is_leaving.store(false, Relaxed);
        let (asked, before) = {
            let state = self.state();
            let running = state.running.as_ref()?;
            let message = &state.admissions[running.admission].message;
            let asked = message.text_for_model.as_ref().unwrap_or(&message.text);
            let persons = running.history.iter().filter(|row| row.role == Role::User);
            let before: Vec<_> = persons.map(|row| Arc::clone(&row.stored)).collect();
            (asked.readable().to_owned(), before)
        };
        let words = chat.words.as_deref().unwrap_or(&asked);
        let titler = Titler {
            storage: Arc::clone(&self.storage),
            llm: Arc::clone(llm),
            route: route.clone(),
            home: self.about.gateway.home.clone(),
            chat: self.part(),
            message: strip(words).to_owned(),
        };
        let questions = before.iter().map(|text| &**text).chain([&*asked]);
        let next = titler.at_once(questions).await;
        let naming = Naming { titler, chat };
        match next {
            Next::Nothing => None,
            Next::Now => {
                self.finish_naming(naming);
                None
            }
            Next::AfterTheTurn => Some(naming),
        }
    }

    /// Asks the model for a title while the chat goes on.
    pub(super) fn finish_naming(self: &Arc<Self>, Naming { titler, chat }: Naming) {
        // The question would make a server load a model again that the person left.
        let may_ask = !self.is_leaving.load(Relaxed);
        let name = async move {
            let title = titler.by_model(may_ask).await;
            if let (Some(title), Some(OnTitle(tell))) = (title, &chat.on_title) {
                tell(titler.chat.to_string(), title);
            }
        };
        tokio::spawn(name.in_current_span());
    }
}
