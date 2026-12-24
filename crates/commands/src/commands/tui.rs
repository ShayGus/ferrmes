//! What the gateway uses of the old server for a terminal, the package `tui_gateway` of Hermes.

mod agents;
mod bounds;
mod catalog;
mod clients;
mod commands;
mod contracts;
mod controls;
mod files;
mod helpers;
mod parked;
mod paths;
mod pictures;
mod reads;
mod repo;
mod scopes;
mod shown;
mod slash;
mod todo;
mod workdir;

use crate::rules::Rule;

pub(super) const OF_AGENTS: &[Rule] = agents::RULES;
pub(super) const OF_BOUNDS: &[Rule] = bounds::RULES;
pub(super) const OF_CATALOG: &[Rule] = catalog::RULES;
pub(super) const OF_CLIENTS: &[Rule] = clients::RULES;
pub(super) const OF_COMMANDS: &[Rule] = commands::RULES;
pub(super) const OF_CONTRACTS: &[Rule] = contracts::RULES;
pub(super) const OF_CONTROLS: &[Rule] = controls::RULES;
pub(super) const OF_FILES: &[Rule] = files::RULES;
pub(super) const OF_HELPERS: &[Rule] = helpers::RULES;
pub(super) const OF_PARKED: &[Rule] = parked::RULES;
pub(super) const OF_PICTURES: &[Rule] = pictures::RULES;
pub(super) const OF_READS: &[Rule] = reads::RULES;
pub(super) const OF_REPO: &[Rule] = repo::RULES;
pub(super) const OF_SCOPES: &[Rule] = scopes::RULES;
pub(super) const OF_SHOWN: &[Rule] = shown::RULES;
pub(super) const OF_SLASH: &[Rule] = slash::RULES;
pub(super) const OF_TODO: &[Rule] = todo::RULES;
pub(super) const OF_WORKDIR: &[Rule] = workdir::RULES;
