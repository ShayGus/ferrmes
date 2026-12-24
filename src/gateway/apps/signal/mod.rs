//! Signal, through the program `signal-cli` that has the account. It is `plugins/platforms/signal` of Hermes.

mod files;
mod incoming;
mod limits;
mod listen;
mod outgoing;
mod people;
mod standalone;
mod text;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    files::RULES,
    incoming::RULES,
    limits::RULES,
    listen::RULES,
    outgoing::RULES,
    people::RULES,
    standalone::RULES,
    text::RULES,
];
