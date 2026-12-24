//! A2A: other agents write to this one, and its tools write to them. It is `plugins/platforms/a2a` of Hermes.
//!
//! The server and the client of the library of Python stay. The rules of the protocol around them are here.

pub(super) mod agents;
pub(super) mod client;
pub(super) mod counts;
pub(super) mod logs;
pub(super) mod messages;
pub(super) mod plugin;
pub(super) mod pushes;
pub(super) mod queries;
pub(super) mod run;
pub(super) mod security;
pub(super) mod server;
pub(super) mod signature;
pub(super) mod tasks;
pub(super) mod turns;
pub(super) mod waiting;

use crate::gateway::{commands::step::Step, rules::live::Live};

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
