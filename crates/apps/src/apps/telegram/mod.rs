//! Telegram.

mod adapter;
mod addresses;
mod admission;
mod album;
mod alone;
mod answers;
mod arrivals;
mod batches;
mod buttons;
mod cards;
mod code;
mod codes;
mod connections;
mod cuts;
mod drafts;
mod edit;
mod errors;
mod events;
mod facts;
mod files;
mod first_round;
mod gates;
mod groups;
mod handlers;
mod held;
mod ids;
mod inline;
mod labels;
mod latex;
mod markdown;
mod media;
mod message;
mod names;
mod network;
mod parts;
mod pauses;
mod people;
mod picker;
mod pictures;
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
mod settings;
mod setup;
mod slots;
mod stars;
mod start;
mod state;
mod stop;
mod tasks;
mod topics;
mod typing;
mod updates;
mod watch;
mod words;

use crate::rules::{HermesError, Rule};

type Done<T> = Result<T, HermesError>;

/// The module of the class that uses the library for Telegram.
const ADAPTER: &str = "plugins.platforms.telegram.adapter";

pub static RULES: &[&[Rule]] = &[
    album::RULES,
    admission::RULES,
    alone::RULES,
    answers::RULES,
    arrivals::RULES,
    batches::RULES,
    buttons::RULES,
    cards::RULES,
    code::RULES,
    codes::RULES,
    connections::RULES,
    cuts::RULES,
    drafts::RULES,
    edit::RULES,
    errors::RULES,
    events::RULES,
    facts::RULES,
    files::RULES,
    first_round::RULES,
    gates::RULES,
    groups::RULES,
    handlers::RULES,
    ids::RULES,
    held::RULES,
    inline::RULES,
    labels::RULES,
    latex::RULES,
    markdown::RULES,
    media::RULES,
    names::RULES,
    network::RULES,
    parts::RULES,
    pauses::RULES,
    people::RULES,
    picker::RULES,
    pictures::RULES,
    plain::RULES,
    polling::RULES,
    prompts::RULES,
    received::RULES,
    recovery::RULES,
    rich::RULES,
    rich_send::RULES,
    routes::RULES,
    send::RULES,
    settings::RULES,
    setup::RULES,
    slots::RULES,
    start::RULES,
    state::RULES,
    stop::RULES,
    topics::RULES,
    typing::RULES,
    updates::RULES,
    watch::RULES,
    words::RULES,
];
