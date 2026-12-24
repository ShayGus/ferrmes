//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence.sqlite.admin.*

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod sqlite_admin_backup;
mod sqlite_admin_base;
mod sqlite_admin_doctor;
mod sqlite_admin_lost_and_found;
mod sqlite_admin_maintenance;
mod sqlite_admin_profile_repair;
mod sqlite_admin_reconcile;
mod sqlite_admin_recovery;
mod sqlite_admin_schema_history;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    sqlite_admin_backup::NAMES,
    sqlite_admin_base::NAMES,
    sqlite_admin_doctor::NAMES,
    sqlite_admin_lost_and_found::NAMES,
    sqlite_admin_maintenance::NAMES,
    sqlite_admin_profile_repair::NAMES,
    sqlite_admin_reconcile::NAMES,
    sqlite_admin_recovery::NAMES,
    sqlite_admin_schema_history::NAMES,
];
