//! Who may write to the gateway, and which chat a message belongs to.

mod activation;
mod adapters;
mod allowed;
mod approvals;
mod ask;
mod bots;
mod command_rights;
mod credentials;
mod dictionary;
mod entry;
mod environment;
mod identity;
mod ingress;
mod keys;
mod layout;
mod loops;
mod model_route;
mod mute;
mod names;
mod nostr;
mod owner;
mod pairing;
mod parked;
mod people;
mod policy;
pub(super) mod prompt;
mod replies;
mod rights;
mod routes;
mod settings;
mod settings_files;
mod shared;
mod source;
mod surface;
mod threads;
mod variables;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    activation::RULES,
    adapters::RULES,
    allowed::RULES,
    approvals::RULES,
    bots::RULES,
    command_rights::RULES,
    credentials::RULES,
    entry::RULES,
    environment::RULES,
    identity::RULES,
    ingress::RULES,
    keys::RULES,
    loops::RULES,
    model_route::RULES,
    mute::RULES,
    names::RULES,
    nostr::RULES,
    owner::RULES,
    pairing::RULES,
    parked::RULES,
    policy::RULES,
    prompt::RULES,
    replies::RULES,
    rights::RULES,
    routes::RULES,
    settings::RULES,
    settings_files::RULES,
    shared::RULES,
    surface::RULES,
    threads::RULES,
    variables::RULES,
    whatsapp::RULES,
];
