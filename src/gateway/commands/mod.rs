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
mod cards;
mod change;
mod choices;
mod client;
mod command;
mod compress;
mod discard;
mod effort;
mod feed;
mod fresh;
mod goals;
mod history;
mod local;
mod login;
mod loose;
mod model;
mod mutate;
mod offer;
mod origin;
mod persona;
mod picker;
mod prompts;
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
mod step;
mod stop;
mod stored;
mod support;
mod switch;
mod tasks;
mod terminal;
mod topic;
mod transcript;
mod typed;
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
    cards::RULES,
    change::RULES,
    choices::RULES,
    client::OF_CLOSE,
    client::OF_OPEN,
    client::OF_REFUSALS,
    client::OF_TURNS,
    client::RULES,
    compress::RULES,
    discard::RULES,
    effort::RULES,
    feed::RULES,
    fresh::RULES,
    goals::RULES,
    history::RULES,
    local::OF_ADAPTER,
    local::OF_CREATE,
    local::OF_ADOPTION,
    local::OF_INFO,
    local::OF_MESSAGES,
    local::OF_OLD,
    local::OF_RESTORE,
    local::OF_STARTUP,
    local::RULES,
    login::RULES,
    model::RULES,
    mutate::RULES,
    offer::RULES,
    origin::RULES,
    persona::RULES,
    picker::RULES,
    prompts::OF_ANSWERS,
    prompts::OF_LEDGER,
    prompts::OF_OBSERVERS,
    prompts::OF_PIN,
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
    terminal::OF_APPROVAL,
    terminal::OF_CHANGE,
    terminal::OF_CHECKPOINTS,
    terminal::OF_CONTEXT,
    terminal::OF_DISCOVERY,
    terminal::OF_DISPLAY,
    terminal::OF_FOLDERS,
    terminal::OF_HANDOFF,
    terminal::OF_IMAGES,
    terminal::OF_KEEP,
    terminal::OF_PROMPTS,
    terminal::OF_REACTIONS,
    terminal::OF_SECRETS,
    terminal::OF_SETTINGS,
    terminal::OF_SETUP,
    terminal::OF_SHELL,
    terminal::OF_WINDOW,
    topic::RULES,
    transcript::RULES,
    typed::OF_OBSERVERS,
    typed::RULES,
    usage::RULES,
    voice::RULES,
    write::RULES,
];
