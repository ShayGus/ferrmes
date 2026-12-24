//! WhatsApp for companies: the service of Meta on the internet. It is `plugins/platforms/whatsapp_cloud` of Hermes.

mod begin;
mod incoming;
mod media;
mod outgoing;
mod prompts;
mod settings;
mod taps;
mod webhook;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    incoming::RULES,
    media::RULES,
    outgoing::RULES,
    prompts::RULES,
    settings::RULES,
    taps::RULES,
    webhook::RULES,
];

/// The file of Hermes that has the bot.
const MODULE: &str = "plugins.platforms.whatsapp_cloud.adapter";
