//! The chat app Matrix. `ferrmes_matrix` does the work of the library `mautrix`.

mod begin;
mod catch_up;
mod connection;
mod events;
mod files;
mod html;
mod inbound;
mod keys;
mod markdown;
mod mentions;
mod order;
mod prompts;
mod reactions;
mod rooms;
mod send;
mod settings;
mod sync;
mod voice;
mod words;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    catch_up::RULES,
    connection::RULES,
    events::RULES,
    files::RULES,
    html::RULES,
    inbound::RULES,
    keys::RULES,
    markdown::RULES,
    mentions::RULES,
    prompts::RULES,
    reactions::RULES,
    rooms::RULES,
    send::RULES,
    settings::RULES,
    sync::RULES,
    voice::RULES,
    words::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.matrix.adapter:";
