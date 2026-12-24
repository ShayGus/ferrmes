//! Signal, through the program `signal-cli` that has the account. It is `plugins/platforms/signal` of Hermes.

mod begin;
mod files;
mod incoming;
mod limits;
mod listen;
mod outgoing;
mod people;
mod standalone;
mod text;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    files::RULES,
    incoming::RULES,
    limits::RULES,
    listen::RULES,
    outgoing::RULES,
    people::RULES,
    standalone::RULES,
    text::RULES,
];
