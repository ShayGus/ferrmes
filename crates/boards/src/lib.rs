//! The boards of Hermes (kanban): their database, the start of workers and the command. And the move of the settings away
//! from the old core.

mod boards;
mod old_core;
mod python;

use ferrmes_objects::Names;

/// The functions of all folders, for `World::new`.
pub static NAMES: [&[Names]; 3] = [boards::NAMES, old_core::NAMES, python::NAMES];
