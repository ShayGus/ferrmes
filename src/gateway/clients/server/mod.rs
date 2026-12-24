//! The parts of the older terminal server that the gateway still uses: its messages, its settings, and the profile of a
//! request.

mod attachments;
mod homes;
mod requests;
mod send;
mod settings;

use crate::gateway::rules::{Rule, live::Live};

pub(super) const RULES: [&[Rule]; 5] = [
    attachments::RULES,
    homes::RULES,
    requests::RULES,
    send::RULES,
    settings::RULES,
];

/// A name of the older server. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}
