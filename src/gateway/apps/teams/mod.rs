//! The chat app Microsoft Teams. The library of Microsoft, the web server and the login stay in Python, and Rust decides
//! what the bot does with the messages.

mod cards;
mod inbound;
mod send;
mod settings;
mod summary;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    cards::RULES,
    inbound::RULES,
    send::RULES,
    settings::RULES,
    summary::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.teams.adapter:";
