//! The chat apps.

mod documents;
mod email;
pub(super) mod kit;
mod mattermost;
mod signal;
pub(super) mod telegram;
mod whatsapp;
mod whatsapp_cloud;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    email::incoming::RULES,
    email::mailbox::RULES,
    email::outgoing::RULES,
    email::run::RULES,
    email::sender::RULES,
    email::servers::RULES,
    email::standalone::RULES,
    email::text::RULES,
    mattermost::files::RULES,
    mattermost::incoming::RULES,
    mattermost::listen::RULES,
    mattermost::outgoing::RULES,
    mattermost::server::RULES,
    mattermost::standalone::RULES,
    signal::files::RULES,
    signal::incoming::RULES,
    signal::limits::RULES,
    signal::listen::RULES,
    signal::outgoing::RULES,
    signal::people::RULES,
    signal::standalone::RULES,
    signal::text::RULES,
    whatsapp::bridge::ports::RULES,
    whatsapp::bridge::process::RULES,
    whatsapp::bridge::start::RULES,
    whatsapp::bridge::state::RULES,
    whatsapp::bridge::token::RULES,
    whatsapp::format::RULES,
    whatsapp::gate::RULES,
    whatsapp::incoming::RULES,
    whatsapp::outgoing::RULES,
    whatsapp::standalone::RULES,
    whatsapp::version::RULES,
    whatsapp_cloud::incoming::RULES,
    whatsapp_cloud::media::RULES,
    whatsapp_cloud::outgoing::RULES,
    whatsapp_cloud::prompts::RULES,
    whatsapp_cloud::settings::RULES,
    whatsapp_cloud::taps::RULES,
    whatsapp_cloud::webhook::RULES,
];
