//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence.workers.* persistence.sqlite.workers.* persistence.housekeeping.* persistence.sqlite.housekeeping.*

#![allow(
    unused_assignments,
    unused_parens,
    reason = "a script writes these files, line by line from Python"
)]

mod housekeeping_maintenance;
mod housekeeping_profile_identity;
mod housekeeping_state_meta;
mod persistence_sqlite_workers_executions;
mod persistence_sqlite_workers_executions_too;
mod sqlite_housekeeping_maintenance;
mod sqlite_housekeeping_portability;
mod sqlite_housekeeping_profile_identity;
mod sqlite_housekeeping_retirement;
mod sqlite_housekeeping_settled_results;
mod sqlite_housekeeping_state_meta;
mod sqlite_workers_compression;
mod sqlite_workers_context;
mod sqlite_workers_gateway;
mod sqlite_workers_lifecycle;
mod sqlite_workers_receipt;
mod sqlite_workers_runtime_workers;
mod workers_compaction;
mod workers_compression;
mod workers_compression_reads;
mod workers_delegations;
mod workers_executions;
mod workers_receipts;
mod workers_sessions;
mod workers_vocabulary;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    housekeeping_maintenance::NAMES,
    housekeeping_profile_identity::NAMES,
    housekeeping_state_meta::NAMES,
    persistence_sqlite_workers_executions::NAMES,
    persistence_sqlite_workers_executions_too::NAMES,
    sqlite_housekeeping_maintenance::NAMES,
    sqlite_housekeeping_portability::NAMES,
    sqlite_housekeeping_profile_identity::NAMES,
    sqlite_housekeeping_retirement::NAMES,
    sqlite_housekeeping_settled_results::NAMES,
    sqlite_housekeeping_state_meta::NAMES,
    sqlite_workers_compression::NAMES,
    sqlite_workers_context::NAMES,
    sqlite_workers_gateway::NAMES,
    sqlite_workers_lifecycle::NAMES,
    sqlite_workers_receipt::NAMES,
    sqlite_workers_runtime_workers::NAMES,
    workers_compaction::NAMES,
    workers_compression::NAMES,
    workers_compression_reads::NAMES,
    workers_delegations::NAMES,
    workers_executions::NAMES,
    workers_receipts::NAMES,
    workers_sessions::NAMES,
    workers_vocabulary::NAMES,
];
