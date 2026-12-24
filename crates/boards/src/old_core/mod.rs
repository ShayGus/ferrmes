//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    reason = "a script writes these files, line by line from Python"
)]

mod left_core_migration;
mod left_core_migration_feature_use;
mod left_core_migration_hints;
mod left_core_migration_homes;
mod left_core_migration_locks;
mod left_core_migration_migrate;
mod left_core_migration_notices;
mod left_core_migration_platform_use;
mod left_core_migration_provider_use;
mod left_core_migration_rows;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    left_core_migration::NAMES,
    left_core_migration_feature_use::NAMES,
    left_core_migration_hints::NAMES,
    left_core_migration_homes::NAMES,
    left_core_migration_locks::NAMES,
    left_core_migration_migrate::NAMES,
    left_core_migration_notices::NAMES,
    left_core_migration_platform_use::NAMES,
    left_core_migration_provider_use::NAMES,
    left_core_migration_rows::NAMES,
];
