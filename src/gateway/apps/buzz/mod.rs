//! Buzz, the chat app of Block for people and agents. It is `plugins/platforms/buzz` of Hermes.
//!
//! Orders go through the program `buzz` of Block. News comes over a connection to the server, or the bot asks for it.

mod answers;
mod channels;
mod cursors;
mod events;
mod files;
mod incoming;
mod keys;
mod links;
mod listen;
mod names;
mod orders;
mod outgoing;
mod run;
mod settings;
mod standalone;

use crate::gateway::rules::{Rule, live::Live};

/// A method of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.buzz.adapter:BuzzAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// A function that needs nothing of Python.
macro_rules! fact {
    ($name:literal, || $work:expr) => {
        $crate::gateway::rules::macros::plain!(concat!("plugins.platforms.buzz.adapter:", $name), &[], || $work)
    };
    ($name:literal, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::plain!(
            concat!("plugins.platforms.buzz.adapter:", $name),
            &[],
            |$call $(, $param: $type)*| $work
        )
    };
}

/// A function of the file that needs Python. `$any` leads to the names of the file.
macro_rules! task {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.buzz.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &$crate::gateway::rules::live::Live::name(call, "plugins.platforms.buzz.adapter:logger");
                $work.await
            }
        )
    };
}

use {app, fact, task};

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    answers::RULES,
    channels::RULES,
    cursors::RULES,
    events::RULES,
    files::RULES,
    incoming::RULES,
    keys::RULES,
    links::RULES,
    listen::RULES,
    names::RULES,
    orders::RULES,
    outgoing::RULES,
    run::RULES,
    settings::RULES,
    standalone::RULES,
];

const MODULE: &str = "plugins.platforms.buzz.adapter";

/// A name that the file of Hermes sees.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("{MODULE}:{name}"))
}
