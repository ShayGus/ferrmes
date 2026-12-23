//! What the gateway uses of the old server for a terminal, the package `tui_gateway` of Hermes.

mod bounds;
mod commands;
mod controls;
mod files;
mod paths;
mod pictures;
mod repo;
mod shown;
mod slash;
mod todo;

use crate::gateway::rules::Rule;

pub(super) const OF_BOUNDS: &[Rule] = bounds::RULES;
pub(super) const OF_COMMANDS: &[Rule] = commands::RULES;
pub(super) const OF_CONTROLS: &[Rule] = controls::RULES;
pub(super) const OF_FILES: &[Rule] = files::RULES;
pub(super) const OF_PICTURES: &[Rule] = pictures::RULES;
pub(super) const OF_REPO: &[Rule] = repo::RULES;
pub(super) const OF_SHOWN: &[Rule] = shown::RULES;
pub(super) const OF_SLASH: &[Rule] = slash::RULES;
pub(super) const OF_TODO: &[Rule] = todo::RULES;
