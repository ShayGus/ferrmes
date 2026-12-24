//! The secrets of a profile: its file with variables, and which of them a task can see.

pub(crate) mod dotenv;
pub(crate) mod elsewhere;
pub(crate) mod env_files;
pub(crate) mod load;
pub(crate) mod scope;
pub(crate) mod snapshot;
pub(crate) mod sources;

use serde::Serialize;

use crate::{
    rules::{Rule, live::Live},
    step::Step,
};

pub static RULES: &[&[Rule]] = &[
    dotenv::RULES,
    elsewhere::RULES,
    env_files::RULES,
    load::RULES,
    scope::RULES,
    snapshot::RULES,
    sources::RULES,
];

/// Writes a warning into the log of another module.
pub(crate) async fn log_warning(near: &Live<'_>, log: &str, args: impl Serialize) -> Step<()> {
    let logger = near.other("logging:getLogger").part_of("", [log]).await?;
    logger.call("warning", args).await
}
