//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: argparse _colorize textwrap

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod argparse;
mod colorize;
mod textwrap;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[argparse::NAMES, colorize::NAMES, textwrap::NAMES];
