//! The chat app LINE.

mod client;
mod inbound;
mod late;
mod media;
mod send;
mod setup;
mod words;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    client::RULES,
    inbound::RULES,
    late::RULES,
    media::RULES,
    send::RULES,
    setup::RULES,
    words::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.line.adapter:";
