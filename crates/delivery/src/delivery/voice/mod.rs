//! The part of the gateway around voice: when it speaks an answer, and a call in a voice channel of Discord. The
//! engines that hear and speak are the ones of Hermes.

mod alike;
mod channel;
mod clips;
mod hand_off;
mod input;
mod live_calls;
mod live_model;
mod modes;
mod reply;
mod speaker;
mod transcripts;

use super::Result;
use crate::rules::{Rule, live::Live, values::Tuple};

pub(super) const RULES: [&[Rule]; 10] = [
    channel::RULES,
    clips::RULES,
    hand_off::RULES,
    input::RULES,
    live_calls::RULES,
    live_model::RULES,
    modes::RULES,
    reply::RULES,
    speaker::RULES,
    transcripts::RULES,
];

/// The text of a voice message, if the engine understood it, and the note about the message for the agent.
type Clip = Tuple<(Option<String>, String)>;

/// `hasattr(object, name)`: also true for a field that is `None`.
async fn has(object: &Live<'_>, name: &str) -> Result<bool> {
    object.function("builtins:hasattr", (object, name)).await
}
