//! The connection to the file, its tables and its start, and the rules of a chat.

mod base;
mod rules;

use ferrmes_objects::Names;

/// The lists of all names.
pub static NAMES: &[&[Names]] = &[base::NAMES, rules::NAMES];
