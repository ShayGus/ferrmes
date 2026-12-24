//! iMessage through the service Photon. A program beside the gateway has the connection to Photon. Its start, its stop,
//! its watchers and its token stay in Python, and Rust decides what the bot does with the messages.

mod content;
mod files;
mod inbound;
mod react;
mod send;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    content::RULES,
    files::RULES,
    inbound::RULES,
    react::RULES,
    send::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.photon.adapter:";
