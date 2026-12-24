//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: logging logging.handlers queue

#![allow(
    unused_assignments,
    unused_mut,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod handlers;
mod logging;
mod queue;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[handlers::NAMES, logging::NAMES, queue::NAMES];
