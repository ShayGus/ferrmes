//! The chat app Matrix. The library `mautrix`, the login and the keys for encrypted rooms stay in Python, and Rust
//! decides what the bot does with the messages.

mod catch_up;
mod events;
mod files;
mod html;
mod inbound;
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

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    catch_up::RULES,
    events::RULES,
    files::RULES,
    html::RULES,
    inbound::RULES,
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
