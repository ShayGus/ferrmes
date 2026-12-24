//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence.authority.* persistence.sqlite.authority.*

#![allow(
    unused_assignments,
    unused_parens,
    reason = "a script writes these files, line by line from Python"
)]

mod authority_admissions;
mod authority_bindings;
mod authority_coordination;
mod authority_runtime;
mod authority_subagents;
mod authority_vocabulary;
mod persistence_sqlite_authority_runtime;
mod persistence_sqlite_authority_runtime_too;
mod sqlite_authority_admission_media;
mod sqlite_authority_admission_owner;
mod sqlite_authority_admission_store;
mod sqlite_authority_admissions;
mod sqlite_authority_binding_api;
mod sqlite_authority_binding_history;
mod sqlite_authority_bindings;
mod sqlite_authority_coordination;
mod sqlite_authority_local;
mod sqlite_authority_local_migration;
mod sqlite_authority_mutation;
mod sqlite_authority_mutation_publish;
mod sqlite_authority_queue_hold;
mod sqlite_authority_runtime_ends;
mod sqlite_authority_runtime_guards;
mod sqlite_authority_runtime_picks;
mod sqlite_authority_runtime_retirement;
mod sqlite_authority_state_compat;
mod sqlite_authority_subagents;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    authority_admissions::NAMES,
    authority_bindings::NAMES,
    authority_coordination::NAMES,
    authority_runtime::NAMES,
    authority_subagents::NAMES,
    authority_vocabulary::NAMES,
    persistence_sqlite_authority_runtime::NAMES,
    persistence_sqlite_authority_runtime_too::NAMES,
    sqlite_authority_admission_media::NAMES,
    sqlite_authority_admission_owner::NAMES,
    sqlite_authority_admission_store::NAMES,
    sqlite_authority_admissions::NAMES,
    sqlite_authority_binding_api::NAMES,
    sqlite_authority_binding_history::NAMES,
    sqlite_authority_bindings::NAMES,
    sqlite_authority_coordination::NAMES,
    sqlite_authority_local::NAMES,
    sqlite_authority_local_migration::NAMES,
    sqlite_authority_mutation::NAMES,
    sqlite_authority_mutation_publish::NAMES,
    sqlite_authority_queue_hold::NAMES,
    sqlite_authority_runtime_ends::NAMES,
    sqlite_authority_runtime_guards::NAMES,
    sqlite_authority_runtime_picks::NAMES,
    sqlite_authority_runtime_retirement::NAMES,
    sqlite_authority_state_compat::NAMES,
    sqlite_authority_subagents::NAMES,
];
