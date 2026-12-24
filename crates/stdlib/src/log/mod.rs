//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: logging logging.handlers

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod handlers;
mod logging;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[handlers::NAMES, logging::NAMES];
