//! Who may write to the gateway, and which chat a message belongs to.

/// A function of Hermes that works in step with Python. The closure reads the arguments, with `?` for a wrong type,
/// and gives the result.
macro_rules! function {
    ($name:expr, $needs:expr, |$call:ident| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, $needs, |$call| {
            Box::pin(async move { Some($crate::gateway::rules::Answer::result($work)) })
        })
        .in_step()
    };
}

mod activation;
mod adapters;
mod admit;
mod allowed;
mod approvals;
mod ask;
mod attachments;
mod bots;
mod busy;
mod command_rights;
mod credentials;
mod dictionary;
mod entry;
mod environment;
mod event;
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
mod plugins;
mod policy;
mod prompt;
mod prompt_answers;
mod quick_programs;
mod replies;
mod rights;
mod routes;
mod settings;
mod settings_files;
mod shared;
mod source;
mod steps;
mod strangers;
mod surface;
mod threads;
mod turn_start;
mod turn_text;
mod typed_commands;
mod variables;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    activation::RULES,
    adapters::RULES,
    admit::RULES,
    allowed::RULES,
    approvals::RULES,
    attachments::RULES,
    bots::RULES,
    busy::RULES,
    command_rights::RULES,
    credentials::RULES,
    entry::RULES,
    environment::RULES,
    event::RULES,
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
    plugins::RULES,
    policy::RULES,
    prompt::RULES,
    prompt_answers::RULES,
    quick_programs::RULES,
    replies::RULES,
    rights::RULES,
    routes::RULES,
    settings::RULES,
    settings_files::RULES,
    shared::RULES,
    strangers::RULES,
    surface::RULES,
    threads::RULES,
    turn_start::RULES,
    turn_text::RULES,
    typed_commands::RULES,
    variables::RULES,
    whatsapp::RULES,
];
