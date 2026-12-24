//! Telegram.

mod adapter;
mod addresses;
mod album;
mod answers;
mod arrivals;
mod batches;
mod buttons;
mod code;
mod codes;
mod cuts;
mod drafts;
mod edit;
mod errors;
mod events;
mod files;
mod gates;
mod groups;
mod handlers;
mod ids;
mod inline;
mod labels;
mod latex;
mod markdown;
mod media;
mod message;
mod names;
mod parts;
mod pauses;
mod people;
mod picker;
mod plain;
mod polling;
mod prompts;
mod received;
mod recovery;
mod rich;
mod rich_send;
mod routes;
mod send;
mod sent;
mod stars;
mod state;
mod tasks;
mod topics;
mod updates;
mod words;

use crate::gateway::rules::{HermesError, Rule};

type Done<T> = Result<T, HermesError>;

/// The module of the class that uses the library for Telegram.
const ADAPTER: &str = "plugins.platforms.telegram.adapter";

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    album::RULES,
    answers::RULES,
    arrivals::RULES,
    batches::RULES,
    buttons::RULES,
    code::RULES,
    codes::RULES,
    cuts::RULES,
    drafts::RULES,
    edit::RULES,
    errors::RULES,
    events::RULES,
    files::RULES,
    gates::RULES,
    groups::RULES,
    handlers::RULES,
    ids::RULES,
    inline::RULES,
    labels::RULES,
    latex::RULES,
    markdown::RULES,
    media::RULES,
    names::RULES,
    parts::RULES,
    pauses::RULES,
    people::RULES,
    picker::RULES,
    plain::RULES,
    polling::RULES,
    prompts::RULES,
    received::RULES,
    recovery::RULES,
    rich::RULES,
    rich_send::RULES,
    routes::RULES,
    send::RULES,
    state::RULES,
    topics::RULES,
    updates::RULES,
    words::RULES,
];
