//! A2A: other agents write to this one, and its tools write to them. It is `plugins/platforms/a2a` of Hermes.
//!
//! The server and the client of the library of Python stay. The rules of the protocol around them are here.

mod agents;
mod client;
mod counts;
mod logs;
mod messages;
mod plugin;
mod pushes;
mod queries;
mod run;
mod security;
mod server;
mod signature;
mod tasks;
mod turns;
mod waiting;

use crate::gateway::{
    commands::step::Step,
    rules::{Rule, live::Live},
};

/// A method of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.a2a.adapter:A2AAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

use app;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    agents::RULES,
    client::RULES,
    counts::RULES,
    logs::RULES,
    messages::RULES,
    plugin::RULES,
    pushes::RULES,
    queries::RULES,
    run::RULES,
    security::RULES,
    server::RULES,
    signature::RULES,
    tasks::RULES,
    turns::RULES,
    waiting::RULES,
];

/// A name of the file with the rules of the protocol.
fn protocol<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("plugins.platforms.a2a.protocol:{name}"))
}

/// A name of the file with the rules of safety.
fn security<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("plugins.platforms.a2a.security:{name}"))
}

/// Adds to a number that counts what happened, such as `tasks_failed`.
async fn count(any: &Live<'_>, name: &str, more: i64) -> Step<()> {
    let metrics = protocol(any, "metrics");
    let number: i64 = metrics.field(name).await?;
    metrics.set(name, number + more).await
}

/// A record of what came from another agent or went to it.
async fn audit(any: &Live<'_>, way: &str, peer: &str, task: &str, text: &str) -> Step<()> {
    security(any, "audit")
        .call("", (way, peer, task, text))
        .await
}
