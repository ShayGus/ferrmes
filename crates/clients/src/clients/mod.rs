//! The programs that show the chats of this gateway: the terminal, the web page and the Desktop app. Each one has a
//! connection to the gateway. It gets the events of its chats and answers the questions of the agent.

mod asks;
mod capable;
mod fanout;
mod lanes;
mod microphone;
mod older;
mod replay;
mod segments;
mod serve;
mod server;
mod socket;
mod wire;

use serde::Serialize;
use serde_json::json;

use super::{
    commands::step::Step,
    rules::{HermesError, Rule, live::Live},
};

pub static RULES: &[&[Rule]] = &[
    asks::RULES,
    capable::RULES,
    fanout::RULES,
    lanes::RULES,
    microphone::RULES[0],
    microphone::RULES[1],
    microphone::RULES[2],
    microphone::RULES[3],
    microphone::RULES[4],
    older::RULES,
    replay::RULES,
    segments::RULES,
    serve::RULES,
    server::RULES[0],
    server::RULES[1],
    server::RULES[2],
    server::RULES[3],
    server::RULES[4],
    server::RULES[5],
    server::RULES[6],
    server::RULES[7],
    server::RULES[8],
    server::RULES[9],
    server::RULES[10],
    socket::RULES,
    wire::RULES,
];

/// A module of Python. Rust can read and set its names.
async fn module<'a>(any: &Live<'a>, name: &str) -> Step<Live<'a>> {
    any.other("importlib:import_module")
        .part_of("", [name])
        .await
}

/// `hasattr(object, name)`.
async fn has(of: &Live<'_>, name: &str) -> Step<bool> {
    of.function("builtins:hasattr", (of, name)).await
}

/// A name of the module of the web sockets. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.ws:{name}"))
}

/// A line for the log. A connection lives long, so the line does not wait for the end of the function.
async fn log(any: &Live<'_>, level: &str, line: impl Serialize) -> Step<()> {
    own(any, "_log").call(level, line).await
}

/// The same with the place of an error.
async fn log_error(
    any: &Live<'_>,
    level: &str,
    line: impl Serialize,
    error: &HermesError,
) -> Step<()> {
    let named = json!({"exc_info": error});
    own(any, "_log").call_named(level, line, named).await
}
