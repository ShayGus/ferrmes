//! Who may write to the gateway, and which chat a message belongs to.

mod adapters;
mod allowed;
mod approvals;
mod bots;
mod command_rights;
mod dictionary;
mod entry;
mod identity;
mod ingress;
mod keys;
mod layout;
mod loops;
mod model_route;
mod mute;
mod nostr;
mod owner;
mod pairing;
mod parked;
mod people;
mod policy;
mod prompt;
mod replies;
mod rights;
mod routes;
mod source;
mod surface;
mod threads;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    adapters::RULES,
    allowed::RULES,
    approvals::RULES,
    bots::RULES,
    command_rights::RULES,
    entry::RULES,
    identity::RULES,
    ingress::RULES,
    keys::RULES,
    loops::RULES,
    model_route::RULES,
    mute::RULES,
    nostr::RULES,
    owner::RULES,
    pairing::RULES,
    parked::RULES,
    policy::RULES,
    prompt::RULES,
    replies::RULES,
    rights::RULES,
    routes::RULES,
    surface::RULES,
    threads::RULES,
    whatsapp::RULES,
];
