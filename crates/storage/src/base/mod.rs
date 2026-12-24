//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence_assembly sqlite_support persistence persistence.core.* persistence.sqlite persistence.sqlite._backend persistence.sqlite._holder persistence.sqlite._registry persistence.sqlite._schema persistence.sqlite._schema_ddl persistence.sqlite.services persistence.sqlite.long_read persistence.sqlite._dashboard_procs persistence.sqlite._state.*

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod core_admin;
mod core_aio;
mod core_artifacts;
mod core_backend;
mod core_canonical;
mod core_context;
mod core_conventions;
mod core_errors;
mod core_health;
mod core_identity;
mod core_io_guard;
mod core_keys;
mod persistence_assembly;
mod sqlite;
mod sqlite_backend;
mod sqlite_dashboard_procs;
mod sqlite_holder;
mod sqlite_long_read;
mod sqlite_registry;
mod sqlite_schema;
mod sqlite_schema_ddl;
mod sqlite_services;
mod sqlite_state_common;
mod sqlite_state_darwinfds;
mod sqlite_state_dbfile;
mod sqlite_state_errors;
mod sqlite_state_guard;
mod sqlite_state_health;
mod sqlite_state_holders;
mod sqlite_state_keys;
mod sqlite_state_lockguard;
mod sqlite_state_lockowners;
mod sqlite_state_readpool;
mod sqlite_state_repair;
mod sqlite_state_write;
mod sqlite_support;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    core_admin::NAMES,
    core_aio::NAMES,
    core_artifacts::NAMES,
    core_backend::NAMES,
    core_canonical::NAMES,
    core_context::NAMES,
    core_conventions::NAMES,
    core_errors::NAMES,
    core_health::NAMES,
    core_identity::NAMES,
    core_io_guard::NAMES,
    core_keys::NAMES,
    persistence_assembly::NAMES,
    sqlite::NAMES,
    sqlite_backend::NAMES,
    sqlite_dashboard_procs::NAMES,
    sqlite_holder::NAMES,
    sqlite_long_read::NAMES,
    sqlite_registry::NAMES,
    sqlite_schema::NAMES,
    sqlite_schema_ddl::NAMES,
    sqlite_services::NAMES,
    sqlite_state_common::NAMES,
    sqlite_state_darwinfds::NAMES,
    sqlite_state_dbfile::NAMES,
    sqlite_state_errors::NAMES,
    sqlite_state_guard::NAMES,
    sqlite_state_health::NAMES,
    sqlite_state_holders::NAMES,
    sqlite_state_keys::NAMES,
    sqlite_state_lockguard::NAMES,
    sqlite_state_lockowners::NAMES,
    sqlite_state_readpool::NAMES,
    sqlite_state_repair::NAMES,
    sqlite_state_write::NAMES,
    sqlite_support::NAMES,
];
