//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    reason = "a script writes these files, line by line from Python"
)]

mod core_canonical;
mod core_context;
mod core_errors;
mod core_io_guard;
mod core_keys;
mod sqlite_state_keys;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    core_canonical::NAMES,
    core_context::NAMES,
    core_errors::NAMES,
    core_io_guard::NAMES,
    core_keys::NAMES,
    sqlite_state_keys::NAMES,
];
