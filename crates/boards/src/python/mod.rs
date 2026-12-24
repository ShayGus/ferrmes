//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    reason = "a script writes these files, line by line from Python"
)]

mod argparse;
mod colorize;
mod textwrap;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[argparse::NAMES, colorize::NAMES, textwrap::NAMES];
