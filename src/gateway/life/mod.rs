//! The life of the gateway: how it starts and ends, and what other programs can read about it.

mod command_line;
mod ledger;
mod lock;
mod memory;
mod pause;
mod process;
mod state;
mod systemd;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    command_line::RULES,
    ledger::RULES,
    memory::RULES,
    pause::RULES,
    process::RULES,
    state::RULES,
    systemd::RULES,
];
