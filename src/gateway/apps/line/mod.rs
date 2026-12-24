//! The chat app LINE. The web server, the calls to LINE with their key and the memory of late answers stay in Python,
//! and Rust decides what the bot does with the messages.

mod inbound;
mod media;
mod send;
mod words;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] =
    &[inbound::RULES, media::RULES, send::RULES, words::RULES];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.line.adapter:";
