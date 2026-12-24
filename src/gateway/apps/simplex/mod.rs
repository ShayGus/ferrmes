//! The chat app `SimpleX`, with a program on this computer that has the account. The connection to this program and the
//! small pictures stay in Python, and Rust decides what the bot does with the messages.

mod files;
mod inbound;
mod send;
mod words;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] =
    &[files::RULES, inbound::RULES, send::RULES, words::RULES];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.simplex.adapter:";
