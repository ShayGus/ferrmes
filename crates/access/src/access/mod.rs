//! Who may write to the gateway, and which chat a message belongs to.

/// A function of Hermes that works in step with Python. The closure reads the arguments, with `?` for a wrong type,
/// and gives the result.
macro_rules! function {
    ($name:expr, $needs:expr, |$call:ident| $work:expr) => {
        $crate::rules::Rule::flow($name, $needs, |$call| {
            Box::pin(async move { Some($crate::rules::Answer::result($work)) })
        })
        .in_step()
    };
}

mod activation;
pub mod adapters;
mod admit;
mod allowed;
mod app_list;
mod app_table;
pub mod app_text;
mod app_work;
mod approvals;
pub mod ask;
mod attachments;
mod bots;
mod busy;
mod chat_list;
mod checked_requests;
mod command_rights;
mod credentials;
pub mod dictionary;
mod display;
mod entry;
mod environment;
mod event;
pub mod identity;
mod ingress;
mod keys;
mod layout;
mod loaders;
mod loops;
mod model_route;
mod mute;
mod names;
mod native_media;
pub mod nostr;
mod open_chats;
mod owner;
mod pairing;
mod parked;
mod people;
mod plugin_app;
mod plugins;
mod policy;
pub mod prompt;
mod prompt_answers;
mod quick_programs;
mod references;
mod replies;
mod reply_files;
mod rights;
mod route_recovery;
mod routes;
pub mod settings;
mod settings_files;
mod shared;
mod source;
pub mod steps;
mod strangers;
mod surface;
mod thread_reset;
mod thread_titles;
mod threads;
mod topics;
mod turn_marks;
mod turn_start;
mod turn_text;
mod turn_values;
mod typed_commands;
mod unnamed;
mod variables;
pub mod whatsapp;

pub use event::is_command;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    activation::RULES,
    adapters::RULES,
    admit::RULES,
    allowed::RULES,
    app_list::RULES,
    app_table::RULES,
    app_text::RULES,
    app_work::RULES,
    approvals::RULES,
    attachments::RULES,
    bots::RULES,
    busy::RULES,
    chat_list::RULES,
    checked_requests::RULES,
    command_rights::RULES,
    credentials::RULES,
    display::RULES,
    entry::RULES,
    environment::RULES,
    event::RULES,
    identity::RULES,
    ingress::RULES,
    keys::RULES,
    loaders::RULES,
    loops::RULES,
    model_route::RULES,
    mute::RULES,
    names::RULES,
    native_media::RULES,
    nostr::RULES,
    open_chats::RULES,
    owner::RULES,
    pairing::RULES,
    parked::RULES,
    plugin_app::RULES,
    plugins::RULES,
    policy::RULES,
    prompt::RULES,
    prompt_answers::RULES,
    quick_programs::RULES,
    references::RULES,
    replies::RULES,
    reply_files::RULES,
    rights::RULES,
    route_recovery::RULES,
    routes::RULES,
    settings::RULES,
    settings_files::RULES,
    shared::RULES,
    strangers::RULES,
    surface::RULES,
    thread_reset::RULES,
    thread_titles::RULES,
    threads::RULES,
    topics::RULES,
    turn_marks::RULES,
    turn_start::RULES,
    turn_text::RULES,
    turn_values::RULES,
    typed_commands::RULES,
    unnamed::RULES,
    variables::RULES,
    whatsapp::RULES,
];
