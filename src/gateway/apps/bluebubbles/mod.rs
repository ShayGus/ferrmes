//! The chat app iMessage, with a `BlueBubbles` server. The web server, the calls that hold the password and the entry of
//! the bot at the server stay in Python, and Rust decides what the bot does with the messages.

mod inbound;
mod send;
mod words;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[inbound::RULES, send::RULES, words::RULES];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.bluebubbles.adapter:";
