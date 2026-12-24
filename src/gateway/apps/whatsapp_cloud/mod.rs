//! WhatsApp for companies: the service of Meta on the internet. It is `plugins/platforms/whatsapp_cloud` of Hermes.

pub(super) mod incoming;
pub(super) mod media;
pub(super) mod outgoing;
pub(super) mod prompts;
pub(super) mod settings;
pub(super) mod taps;
pub(super) mod webhook;

/// The file of Hermes that has the bot.
const MODULE: &str = "plugins.platforms.whatsapp_cloud.adapter";
