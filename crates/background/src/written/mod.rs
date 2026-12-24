//! The functions that `test-kit/port.py` wrote: the rest of the timed jobs, and what else a gateway needs of the
//! modules in `test-kit/lists/asked_helpers.txt`. `shared` has whole modules, because other packages use them too.

mod cron;
mod helpers;
mod shared;

use ferrmes_objects::Names;

/// All names of these functions.
pub static NAMES: &[&[Names]] = &[cron::NAMES, helpers::NAMES, shared::NAMES];
