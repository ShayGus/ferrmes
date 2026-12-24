//! The helpers of Hermes for a conversation: its commands, its rules and its texts.
//!
//! The agent has its own copy of them in Python. These functions are for the gateway, which also needs them when no
//! agent runs.

mod activity;
mod bots;
mod commands;
mod desktop;
mod display;
mod goals;
mod heartbeat;
mod held;
mod hints;
mod history;
mod loops;
mod menus;
mod people;
mod questions;
mod results;
mod skills;
mod skins;
mod trace;
mod turns;

use ferrmes_base::{files, python, rules};
use ferrmes_commands::commands::{loose, step};

pub use turns::uids::NEW_UID;

use rules::Rule;

pub static RULES: &[&[Rule]] = &[
    commands::RULES,
    menus::RULES,
    turns::RULES,
    results::RULES,
    people::RULES,
    hints::RULES,
    activity::RULES,
    questions::RULES,
    trace::RULES,
    skills::folders::RULES,
    skills::front::RULES,
    skills::commands::RULES,
    skills::messages::RULES,
    skills::bundles::RULES,
    goals::RECORDS,
    goals::progress::RULES,
    goals::store::RULES,
    goals::gates::RULES,
    goals::judge::RULES,
    goals::manager::RULES,
    goals::command::RULES,
    heartbeat::RULES,
    loops::RULES,
    skins::RULES,
    display::RULES,
    desktop::lease::RULES,
    desktop::memory::RULES,
    desktop::place::RULES,
    desktop::processes::RULES,
    desktop::sandbox::RULES,
    desktop::screen::RULES,
    bots::failures::RULES,
    bots::mailbox::RULES,
    bots::receipts::RULES,
    bots::relay::RULES,
    bots::roster::RULES,
    history::cleanup::RULES,
    history::export::RULES,
    history::owners::RULES,
    history::times::RULES,
];
