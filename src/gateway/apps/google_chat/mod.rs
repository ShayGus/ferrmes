//! The chat app Google Chat. The libraries of Google, the login and the stream of new messages stay in Python, and Rust
//! decides what the bot does with the messages.

mod cards;
mod files;
mod inbound;
mod problems;
mod send;
mod settings;
mod setup;
mod threads;
mod typing;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    cards::RULES,
    files::RULES,
    inbound::RULES,
    problems::RULES,
    send::RULES,
    settings::RULES,
    setup::RULES,
    threads::RULES,
    typing::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.google_chat.adapter:";
