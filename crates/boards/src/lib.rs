//! The boards of Hermes (kanban): their database, the start of workers and the command. And the move of the settings away
//! from the old core.

mod boards;
mod old_core;

use ferrmes_objects::Names;

/// The functions of both folders, for `World::new`.
pub static NAMES: [&[Names]; 2] = [boards::NAMES, old_core::NAMES];
