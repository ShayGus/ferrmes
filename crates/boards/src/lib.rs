//! The boards of Hermes (kanban): their database, the start of workers and the command. And the move of the settings away
//! from the old core. And the setup of WhatsApp Cloud and Photon in the terminal.

mod boards;
mod old_core;
mod python;
mod setup;

use ferrmes_objects::Names;

/// The functions of the boards and of the move of the settings.
pub static NAMES: [&[Names]; 3] = [boards::NAMES, old_core::NAMES, python::NAMES];
/// The functions of chat apps for their setup in the terminal.
pub static SETUP: &[Names] = setup::NAMES;
