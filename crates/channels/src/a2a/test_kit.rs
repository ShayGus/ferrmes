//! Convert the Hermes task arguments to the types of the A2A adapter.

use super::protocol::{Identity, Outcome, State, Wire};
use serde_json::Value;

pub use super::{
    protocol::{SSE_DONE, data, error, extract_context_id, extract_message_id, message, result},
    security::{filter_inbound, frame},
};

#[must_use]
pub fn now_iso() -> String {
    Wire::Live.iso()
}

#[must_use]
pub fn text_message(role: &str, text: &str, context: &str) -> Value {
    Wire::Live.text_message(role, text, context)
}

fn state(name: &str) -> Option<State> {
    [
        State::Submitted,
        State::Working,
        State::InputRequired,
        State::Completed,
        State::Failed,
        State::Canceled,
        State::Rejected,
    ]
    .into_iter()
    .find(|state| state.name() == name)
}

#[must_use]
pub fn task(task: String, context: String, name: &str, reply: String) -> Option<Value> {
    let outcome = Outcome::new(state(name)?, reply);
    Some(Wire::Live.task(&Identity { task, context }, &outcome))
}

#[must_use]
pub fn update(task: String, context: String, name: &str, reply: &str) -> Option<Value> {
    Some(Wire::Live.update(&Identity { task, context }, state(name)?, reply))
}

#[must_use]
pub fn artifact_update(task: String, context: String, reply: &str) -> Value {
    Wire::Live.artifact_update(&Identity { task, context }, reply)
}
