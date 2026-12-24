//! Who may write into a chat, and the repair of the file.

mod admin;
mod authority;

use ferrmes_objects::Names;

/// The lists of all names.
pub static NAMES: &[&[Names]] = &[admin::NAMES, authority::NAMES];
