//! Slack.
//!
//! The package `ferrmes-slack` has what the libraries `slack_bolt` and `slack_sdk` do for Hermes: the calls to Slack and
//! the live connection.

mod addresses;
mod assistant;
mod blocks;
mod cards;
mod connection;
mod downloads;
mod event;
mod files;
mod forwards;
mod inbound;
mod kit;
mod lanes;
mod message;
mod people;
mod plugin;
mod send;
mod settings;
mod slash;
mod start;
mod state;
mod stream;
mod threads;
mod typing;
mod uploads;
mod values;
mod vault;

use serde_json::{Value, json};

use crate::{
    commands::step::new,
    rules::{HermesError, Rule, live::Live},
};

pub static RULES: &[&[Rule]] = &[
    addresses::RULES,
    assistant::RULES,
    blocks::RULES,
    cards::RULES,
    connection::RULES,
    downloads::RULES,
    event::RULES,
    files::RULES,
    forwards::RULES,
    inbound::RULES,
    kit::RULES,
    lanes::RULES,
    message::RULES,
    people::RULES,
    plugin::RULES,
    send::RULES,
    settings::RULES,
    slash::RULES,
    start::RULES,
    state::RULES,
    stream::RULES,
    threads::RULES,
    typing::RULES,
    uploads::RULES,
    values::RULES,
    vault::RULES,
];

/// The file of Hermes that has most of the code for Slack. A test of Hermes can replace a name in it.
const HERE: &str = "plugins.platforms.slack.adapter:";

/// An answer of Slack without the form that it always has.
fn broken() -> HermesError {
    HermesError::new(
        "builtins:AttributeError",
        "the answer of Slack has another form",
    )
}

const RESULT: &str = "gateway.platforms.base:SendResult";

/// The result for a message that Slack took.
fn sent(time: &Value, answer: &Live<'_>) -> Value {
    new(
        RESULT,
        (),
        json!({"success": true, "message_id": time, "raw_response": answer}),
    )
}

fn not_sent(problem: &str) -> Value {
    new(RESULT, (), json!({"success": false, "error": problem}))
}
