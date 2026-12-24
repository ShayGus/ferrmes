//! The chat app `SimpleX`, with a program on this computer that has the account.

mod files;
mod inbound;
mod listen;
mod pictures;
mod send;
mod setup;
mod words;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    files::RULES,
    inbound::RULES,
    listen::RULES,
    pictures::RULES,
    send::RULES,
    setup::RULES,
    words::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.simplex.adapter:";
