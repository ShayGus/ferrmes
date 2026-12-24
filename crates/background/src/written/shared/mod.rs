//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: --asked hermes_cli.sqlite_safe_read hermes_cli.sqlite_util

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod sqlite_safe_read;
mod sqlite_util;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[sqlite_safe_read::NAMES, sqlite_util::NAMES];
