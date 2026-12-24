//! The settings of a home. `config.yaml` has those of the user.
//!
//! What a file had stays in the memory of the module of Hermes that read it, with the version of the file. So a task
//! that reads the settings twice gets the same object, and a change of the file counts at once.

pub(crate) mod backend;
mod backups;
pub(crate) mod config;
mod env_refs;
mod errors;
pub(crate) mod files;
mod layout;
pub(crate) mod managed;
mod merge;
pub(crate) mod read;
mod shared;
mod store;
mod terminal;

use std::path::PathBuf;

use ferrmes_access::access::dictionary::Dictionary;

use crate::{
    helpers::{folders, homes::active},
    rules::{HermesError, Rule, live::Live},
    step::Step,
};

pub static RULES: &[&[Rule]] = &[
    backend::RULES,
    backups::RULES,
    config::RULES,
    env_refs::RULES,
    errors::RULES,
    files::RULES,
    layout::RULES,
    managed::RULES,
    merge::RULES,
    read::RULES,
    store::RULES,
    terminal::RULES,
];

/// `config.yaml` of the active home.
pub(crate) async fn path_of_config(near: &Live<'_>) -> Step<PathBuf> {
    Ok(active(near).await?.join(backend::FILE))
}

/// The program that has the files of the active home in its hands.
async fn manager(near: &Live<'_>) -> Step<Option<String>> {
    folders::manager(near, None, true).await
}

/// The settings that the program got from the one that started it. A worker of a server must not read others.
pub(crate) async fn worker<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    match near
        .other("agent.safe_worker_policy:worker_config_snapshot")
        .make("", ())
        .await
    {
        Err(error) if is_missing(&error, "agent") => Ok(None),
        settings => settings,
    }
}

/// Whether Python has no package with this name.
fn is_missing(error: &HermesError, package: &str) -> bool {
    let name = error.field("name").as_str().unwrap_or_default();
    error.is("builtins:ModuleNotFoundError")
        && (name == package || package.starts_with(&format!("{name}.")))
}
