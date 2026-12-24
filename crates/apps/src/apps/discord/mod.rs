//! The chat app Discord. `crates/discord` has the classes of `discord.py`, and this part decides
//! what the bot does with them.

mod access;
mod alerts;
mod bridge;
mod call;
mod cards;
mod connect;
mod context;
mod events;
mod files;
mod gates;
mod grok;
mod inbound;
mod life;
mod missed;
mod places;
mod plugin;
mod recovery;
mod send;
mod settings;
mod signs;
mod slash;
mod speak;
mod state;
mod sync;
mod tasks;
mod threads;
mod tree;
mod typing;
mod uploads;
mod views;
mod voice;
mod words;

use serde_json::Value;

use super::things::{field_of_each, fields, result};
use crate::{
    commands::step::Step,
    python::{is_true, str_of},
    rules::{Rule, live::Live},
};

pub static RULES: &[&[Rule]] = &[
    access::RULES,
    alerts::RULES,
    bridge::RULES,
    call::RULES,
    cards::RULES,
    connect::RULES,
    context::RULES,
    events::RULES,
    files::RULES,
    gates::RULES,
    grok::RULES,
    inbound::RULES,
    life::RULES,
    missed::RULES,
    places::RULES,
    plugin::RULES,
    recovery::RULES,
    send::RULES,
    settings::RULES,
    signs::RULES,
    slash::RULES,
    speak::RULES,
    state::RULES,
    sync::RULES,
    threads::RULES,
    tree::RULES,
    typing::RULES,
    uploads::RULES,
    views::COMMON,
    &views::COMMON_INSIDE,
    views::approval::RULES,
    &views::approval::INSIDE,
    views::clarify::RULES,
    views::code::RULES,
    views::code::CARD,
    &views::code::INSIDE,
    views::confirm::RULES,
    views::picker::RULES,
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
