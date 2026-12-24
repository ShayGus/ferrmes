//! iMessage through the service Photon. A program beside the gateway has the connection to Photon, because Photon gives
//! only a package for Node.

mod account;
mod begin;
mod content;
mod files;
mod folder;
mod inbound;
mod packages;
mod program;
mod react;
mod record;
mod run;
mod send;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    account::RULES,
    begin::RULES,
    content::RULES,
    files::RULES,
    folder::RULES,
    inbound::RULES,
    packages::RULES,
    program::RULES,
    react::RULES,
    record::RULES,
    run::RULES,
    send::RULES,
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.photon.adapter:";
