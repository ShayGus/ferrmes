//! Slack.
//!
//! The objects of `slack_bolt` and `slack_sdk` stay in Python: the connection, the clients and their answers. So does
//! what holds a token of the bot, and what starts and stops the connection.

mod addresses;
mod assistant;
mod blocks;
mod cards;
mod connection;
mod event;
mod files;
mod forwards;
mod inbound;
mod kit;
mod message;
mod people;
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
    event::RULES,
    files::RULES,
    forwards::RULES,
    inbound::RULES,
    kit::RULES,
    message::RULES,
    people::RULES,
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
