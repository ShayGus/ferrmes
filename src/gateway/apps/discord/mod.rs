//! The chat app Discord. The classes of `discord.py` stay in Python, and Rust decides what the bot does with them.

mod access;
mod bridge;
mod cards;
mod context;
mod events;
mod files;
mod gates;
mod inbound;
mod places;
mod recovery;
mod send;
mod settings;
mod signs;
mod slash;
mod state;
mod sync;
mod threads;
mod uploads;
mod voice;
mod words;

use serde_json::Value;

use super::things::{field_of_each, fields, result};
use crate::gateway::{
    commands::step::Step,
    python::{is_true, str_of},
    rules::{Rule, live::Live},
};

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    access::RULES,
    bridge::RULES,
    cards::RULES,
    context::RULES,
    events::RULES,
    files::RULES,
    gates::RULES,
    inbound::RULES,
    places::RULES,
    recovery::RULES,
    send::RULES,
    settings::RULES,
    signs::RULES,
    slash::RULES,
    state::RULES,
    sync::RULES,
    threads::RULES,
    uploads::RULES,
    voice::RULES,
    words::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.discord.adapter:";

/// The text of `str(value or "")`, for the number of a person, of a channel or of a message.
fn id(value: Option<&Value>) -> String {
    value.filter(|value| is_true(value)).map_or_default(str_of)
}

/// `isinstance(thing, discord.Class)`.
async fn is_a_discord(thing: &Live<'_>, class: &str) -> Step<bool> {
    thing.is_one_of(&[&format!("{HERE}discord.{class}")]).await
}

/// `thing == other`. Discord compares people and channels by their number.
async fn is_equal(thing: &Live<'_>, other: Live<'_>) -> Step<bool> {
    thing.function("operator:eq", (thing, other)).await
}

/// A text of Hermes in the language of the person.
async fn say(me: &Live<'_>, key: &str, named: Value) -> Step<String> {
    me.other(&format!("{HERE}t"))
        .call_named("", [key], named)
        .await
}
