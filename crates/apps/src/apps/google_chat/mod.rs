//! The chat app Google Chat. `ferrmes_google_chat` does the work of the libraries of Google.

mod begin;
mod cards;
mod connection;
mod files;
mod inbound;
mod login;
mod problems;
mod send;
mod settings;
mod setup;
mod threads;
mod typing;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    cards::RULES,
    connection::RULES,
    files::RULES,
    inbound::RULES,
    login::RULES,
    problems::RULES,
    send::RULES,
    settings::RULES,
    setup::RULES,
    threads::RULES,
    typing::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.google_chat.adapter:";
