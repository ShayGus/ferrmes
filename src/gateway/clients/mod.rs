//! The programs that show the chats of this gateway: the terminal, the web page and the Desktop app. Each one has a
//! connection to the gateway. It gets the events of its chats and answers the questions of the agent.

mod asks;
mod capable;
mod fanout;
mod replay;
mod segments;
mod wire;

use super::{
    commands::step::Step,
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[&[Rule]] = &[
    asks::RULES,
    capable::RULES,
    fanout::RULES,
    replay::RULES,
    segments::RULES,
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
