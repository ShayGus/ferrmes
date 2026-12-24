//! The commands of a person and of a client: they show, change and end the chats.

/// A command that a person writes in a chat app. The function gets the place of the message and gives the answer.
macro_rules! command {
    ($name:literal, $work:path) => {
        $crate::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let place = $crate::commands::command::Place::of_event(&call).await?;
                Some($crate::rules::Answer::result($work(&place).await))
            })
        })
        .in_step()
    };
}

/// Another function of Hermes. The closure reads the arguments, with `?` for a wrong type, and gives the result.
#[macro_export]
macro_rules! function {
    ($name:expr, |$call:ident| $work:expr) => {
        $crate::rules::Rule::flow($name, &[], |$call| {
            Box::pin(async move { $crate::rules::macros::answer($work) })
        })
    };
}

pub use function;

mod agents;
mod app_model;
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
mod editor;
mod effort;
mod feed;
mod fresh;
mod goals;
mod history;
mod hold;
mod local;
mod login;
pub mod loose;
mod model;
mod mutate;
mod offer;
mod origin;
mod persona;
mod picker;
mod picks;
mod projects;
mod prompts;
pub use ferrmes_base::quoting;
mod reload;
mod report;
mod restart;
mod resume;
mod retire;
mod retry;
mod rollback;
mod save;
pub mod server;
mod settings;
mod status;
pub mod step;
mod stop;
mod stored;
mod support;
mod switch;
mod tasks;
mod terminal;
mod topic;
mod transcript;
mod tui;
mod typed;
mod usage;
mod voice;
mod watch;
mod write;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    agents::RULES,
    app_model::RULES,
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
    editor::OF_BORROW,
    editor::OF_CHECK,
    editor::OF_CONSENT,
    editor::OF_HELD,
    editor::OF_TOOLS,
    effort::RULES,
    feed::RULES,
    fresh::RULES,
    goals::RULES,
    history::RULES,
    hold::RULES,
    local::OF_ADAPTER,
    local::OF_ADOPTION,
    local::OF_CREATE,
    local::OF_INFO,
    local::OF_MESSAGES,
    local::OF_OLD,
    local::OF_OPEN,
    local::OF_PRUNE,
    local::OF_RESTORE,
    local::OF_ROUTE,
    local::OF_STARTUP,
    local::OF_SUGGESTION,
    local::OF_TITLE,
    local::RULES,
    login::RULES,
    model::RULES,
    mutate::RULES,
    offer::RULES,
    origin::RULES,
    persona::RULES,
    picker::RULES,
    picks::OF_CHAT,
    picks::OF_CHAT_COMPRESS,
    picks::OF_COMPACT,
    picks::OF_ENGINE,
    picks::OF_LATER,
    picks::OF_MODEL,
    picks::OF_POLICY,
    picks::OF_PROVIDER,
    projects::OF_PAGING,
    projects::OF_POLICY,
    projects::OF_REQUESTS,
    projects::OF_TREE,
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
    server::OF_AROUND,
    server::OF_BILLING,
    server::OF_BROWSER,
    server::OF_CONNECTOR_RULES,
    server::OF_CONNECTORS,
    server::OF_FACTS,
    server::OF_FIRST_RUN,
    server::OF_FOREIGN,
    server::OF_KEYS,
    server::OF_MANAGE,
    server::OF_MCP,
    server::OF_NUMBERS,
    server::OF_OAUTH,
    server::OF_PET_MAKING,
    server::OF_PETS,
    server::OF_PICTURE_MAKING,
    server::OF_PLUGINS,
    server::OF_PROGRAM,
    server::OF_RECENT,
    server::OF_ROSTER,
    server::OF_SCREEN,
    server::OF_SHARE,
    server::OF_SMALL,
    server::OF_TREES,
    server::OF_VAULT,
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
    terminal::OF_INVENTORY,
    terminal::OF_INVENTORY_KEPT,
    terminal::OF_INVENTORY_POLICY,
    terminal::OF_KEEP,
    terminal::OF_METER,
    terminal::OF_ONBOARDING,
    terminal::OF_ONESHOT,
    terminal::OF_PLACE,
    terminal::OF_PLUGINS,
    terminal::OF_PROMPTS,
    terminal::OF_REACTIONS,
    terminal::OF_REFINE,
    terminal::OF_SECRETS,
    terminal::OF_SETTINGS,
    terminal::OF_SETUP,
    terminal::OF_SHELL,
    terminal::OF_SIDE,
    terminal::OF_SPENT,
    terminal::OF_WINDOW,
    tui::OF_AGENTS,
    tui::OF_BOUNDS,
    tui::OF_CATALOG,
    tui::OF_CLIENTS,
    tui::OF_COMMANDS,
    tui::OF_CONTRACTS,
    tui::OF_CONTROLS,
    tui::OF_FILES,
    tui::OF_HELPERS,
    tui::OF_PARKED,
    tui::OF_PICTURES,
    tui::OF_READS,
    tui::OF_REPO,
    tui::OF_SCOPES,
    tui::OF_SHOWN,
    tui::OF_SLASH,
    tui::OF_TODO,
    tui::OF_WORKDIR,
    topic::RULES,
    transcript::RULES,
    typed::OF_OBSERVERS,
    typed::RULES,
    usage::RULES,
    voice::RULES,
    watch::OF_ALIVE,
    watch::OF_CHATS,
    watch::OF_ENDING,
    watch::OF_FILES,
    watch::OF_IDLE,
    watch::OF_NOTICES,
    watch::OF_PET,
    watch::OF_ROOMS,
    watch::OF_SCREENS,
    watch::OF_SESSIONS,
    watch::OF_SKINS,
    watch::OF_TICK,
    write::RULES,
];
