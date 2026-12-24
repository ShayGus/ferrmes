//! The forms that Hermes gives to the values in the file.
//!
//! The Python programs of Hermes use the same file, so each stored byte must be the same. All rules that exist only
//! because Hermes is written in Python are in this module, and the rest of the package does not know them.

mod content;
pub(crate) mod json;
mod links;
mod number;
mod provider_json;
pub(crate) mod repr;
mod text;

pub(crate) use content::{content_from_text, content_repr, content_to_cell};
pub(crate) use links::StoredLinks;
pub(crate) use number::{cell_to_f64, check_integer};
pub(crate) use provider_json::{provider_json_from_text, provider_json_to_text};
#[cfg(target_os = "linux")]
pub(crate) use text::is_whitespace;
pub(crate) use text::{is_blank, strip};

/// The place of most log lines that Hermes writes about the database.
pub(crate) const LOG: &str = "hermes_state";
