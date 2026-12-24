//! Routes, rooms of many bots, background work and cleaning.

mod gateway;
mod workers;

use ferrmes_objects::Names;

/// The lists of all names.
pub static NAMES: &[&[Names]] = &[gateway::NAMES, workers::NAMES];
