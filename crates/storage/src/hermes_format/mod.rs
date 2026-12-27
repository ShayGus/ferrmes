//! The forms that Hermes gives to the values in the file.
//!
//! The Python programs of Hermes use the same file, so each stored byte must be the same. All rules that exist only
//! because Hermes is written in Python are in this module, and the rest of the package does not know them.

mod content;
pub(crate) mod json;
mod links;
mod number;
mod os_error;
mod path;
mod provider_json;
mod python_json;
pub(crate) mod repr;
mod text;

pub(crate) use content::{content_from_text, content_repr, content_to_cell};
pub(crate) use links::StoredLinks;
pub(crate) use number::{
    cell_to_f64, cell_to_int, check_integer, for_sqlite, parse_hex, parse_integer,
};
pub use os_error::os_error;
pub(crate) use os_error::os_error_with;
pub(crate) use path::{abspath, normpath, path_text, show_path};
pub(crate) use provider_json::provider_json_to_text;
pub(crate) use python_json::{python_json, python_json_in_lines};
pub(crate) use text::{is_blank, is_whitespace, is_word, strip, utf8_error};

/// The place of most log lines that Hermes writes about the database.
pub(crate) const LOG: &str = "hermes_state";
