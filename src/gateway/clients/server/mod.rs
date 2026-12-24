//! The parts of the older terminal server that the gateway still uses: its messages, its settings, and the profile of a
//! request.

mod attachments;
mod homes;
mod pets;
mod pictures;
mod requests;
mod send;
mod settings;
mod trees;
mod words;

use crate::gateway::rules::{Rule, live::Live};

pub(super) const RULES: [&[Rule]; 9] = [
    attachments::RULES,
    homes::RULES,
    pets::RULES,
    pictures::RULES,
    requests::RULES,
    send::RULES,
    settings::RULES,
    trees::RULES,
    words::RULES,
];

/// A name of the older server. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}
