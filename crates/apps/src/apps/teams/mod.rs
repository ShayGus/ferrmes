//! The chat app Microsoft Teams. `ferrmes_teams` does the work of the library of Microsoft.

mod begin;
mod cards;
mod connection;
mod inbound;
mod send;
mod settings;
mod summary;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    cards::RULES,
    connection::RULES,
    inbound::RULES,
    send::RULES,
    settings::RULES,
    summary::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.teams.adapter:";
