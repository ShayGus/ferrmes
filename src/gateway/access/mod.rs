//! Who may write to the gateway, and which chat a message belongs to.

mod adapters;
mod allowed;
mod bots;
mod command_rights;
mod entry;
mod identity;
mod keys;
mod layout;
mod loops;
mod mute;
mod nostr;
mod pairing;
mod people;
mod prompt;
mod rights;
mod routes;
mod source;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    adapters::RULES,
    allowed::RULES,
    bots::RULES,
    command_rights::RULES,
    entry::RULES,
    identity::RULES,
    keys::RULES,
    loops::RULES,
    nostr::RULES,
    mute::RULES,
    pairing::RULES,
    prompt::RULES,
    rights::RULES,
    routes::RULES,
    whatsapp::RULES,
];
