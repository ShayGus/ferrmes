//! The commands of a person and of a client: they show, change and end the chats.

/// A command that a person writes in a chat app. The function gets the place of the message and gives the answer.
macro_rules! command {
    ($name:literal, $work:path) => {
        $crate::gateway::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let place = $crate::gateway::commands::command::Place::of_event(&call).await?;
                Some($crate::gateway::rules::Answer::result($work(&place).await))
            })
        })
        .in_step()
    };
}

/// Another function of Hermes. The closure reads the arguments, with `?` for a wrong type, and gives the result.
macro_rules! function {
    ($name:expr, |$call:ident| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, &[], |$call| {
            Box::pin(async move { Some($crate::gateway::rules::Answer::result($work)) })
        })
    };
}

mod agents;
mod approval;
mod background;
mod billing;
mod branch;
mod change;
mod command;
mod compress;
mod discard;
mod effort;
mod fresh;
mod goals;
mod login;
pub(super) mod loose;
mod model;
mod mutate;
mod offer;
mod origin;
mod persona;
mod picker;
mod quoting;
mod reload;
mod report;
mod restart;
mod resume;
mod retire;
mod retry;
mod rollback;
mod save;
mod settings;
mod status;
pub(super) mod step;
mod stop;
mod stored;
mod support;
mod switch;
mod tasks;
mod topic;
mod transcript;
mod usage;
mod voice;
mod write;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    agents::RULES,
    approval::RULES,
    background::RULES,
    billing::RULES,
    branch::RULES,
    change::RULES,
    compress::RULES,
    discard::RULES,
    effort::RULES,
    fresh::RULES,
    goals::RULES,
    login::RULES,
    model::RULES,
    mutate::RULES,
    offer::RULES,
    origin::RULES,
    persona::RULES,
    picker::RULES,
    reload::RULES,
    report::RULES,
    restart::RULES,
    resume::RULES,
    retire::RULES,
    retry::RULES,
    rollback::RULES,
    save::RULES,
    settings::RULES,
    status::RULES,
    stop::RULES,
    stored::OF_HELPERS,
    stored::OF_PAGES,
    stored::RULES,
    support::RULES,
    switch::RULES,
    tasks::RULES,
    topic::RULES,
    transcript::RULES,
    usage::RULES,
    voice::RULES,
    write::RULES,
];
