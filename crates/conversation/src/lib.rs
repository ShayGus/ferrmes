//! The helpers of Hermes for a conversation: its commands, its rules and its texts.
//!
//! The agent has its own copy of them in Python. These functions are for the gateway, which also needs them when no
//! agent runs.

mod activity;
mod commands;
mod hints;
mod menus;
mod people;
mod results;
mod turns;

use ferrmes_base::{python, rules};
use ferrmes_commands::commands::{loose, step};

use rules::Rule;

pub static RULES: &[&[Rule]] = &[
    commands::RULES,
    menus::RULES,
    turns::RULES,
    results::RULES,
    people::RULES,
    hints::RULES,
    activity::RULES,
];
