//! The chat app iMessage, with a `BlueBubbles` server.

mod inbound;
mod send;
mod server;
mod setup;
mod words;

use crate::rules::Rule;
use send::{in_words, quote};

pub static RULES: &[&[Rule]] = &[
    inbound::RULES,
    send::RULES,
    server::RULES,
    setup::RULES,
    words::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.bluebubbles.adapter:";
