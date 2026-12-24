//! Chats and messages.

mod conversations;

use ferrmes_objects::Names;

/// The lists of all names.
pub static NAMES: &[&[Names]] = &[conversations::NAMES];
