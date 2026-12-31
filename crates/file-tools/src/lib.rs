//! The tools `read_file`, `write_file`, `patch` and `search_files`.
//!
//! The answers, the files and the refusals are the ones of Hermes Agent v1.0.8 (`tools/builtin/files/`). Many texts and
//! rules are from there (MIT, see `test-kit/HERMES-LICENSE`).

mod answer;
mod arguments;
mod commands;
mod difflib;
mod documents;
mod escapes;
mod file_tools;
mod fnmatch;
mod fuzzy;
mod guards;
mod kinds;
mod ledger;
mod line_endings;
mod lint;
mod listing;
mod operations;
mod pages;
mod patch_tool;
mod places;
mod posix;
mod python;
mod read_tool;
mod references;
mod results;
mod safety;
mod schemas;
mod script;
mod search;
mod search_output;
mod search_tool;
mod secret_file;
mod settings;
mod state;
mod syntax;
mod task;
mod v4a;
mod version;
mod write_tool;

pub use difflib::close_matches;
pub use file_tools::{ChatShell, FileTools};
pub use references::{Attached, ChatOfReferences};
pub use settings::FileToolSettings;

/// A pattern of this crate.
fn regex(pattern: &str) -> regex::Regex {
    #[expect(
        clippy::expect_used,
        reason = "each pattern is a constant, and a test uses it"
    )]
    regex::Regex::new(pattern).expect("a valid pattern")
}
