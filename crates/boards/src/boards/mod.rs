//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    reason = "a script writes these files, line by line from Python"
)]

mod kanban;
mod kanban_boards;
mod kanban_constants;
mod kanban_db;
mod kanban_db_boards;
mod kanban_db_connect;
mod kanban_db_context;
mod kanban_db_default_assignee;
mod kanban_db_dispatch;
mod kanban_db_graph;
mod kanban_db_notify;
mod kanban_db_project_link;
mod kanban_db_respawn_guard;
mod kanban_db_schedule;
mod kanban_db_workspace;
mod kanban_decompose;
mod kanban_diagnostics;
mod kanban_notify_thread;
mod kanban_ops;
mod kanban_output;
mod kanban_owner_recovery;
mod kanban_parser;
mod kanban_pr_acceptance;
mod kanban_pr_acceptance_store;
mod kanban_resume_guard;
mod kanban_specify;
mod kanban_swarm;
mod kanban_transfer;
mod kanban_worker_env;
mod kanban_worker_log;
mod kanban_worker_preflight;
mod kanban_workflow;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    kanban::NAMES,
    kanban_boards::NAMES,
    kanban_constants::NAMES,
    kanban_db::NAMES,
    kanban_db_boards::NAMES,
    kanban_db_connect::NAMES,
    kanban_db_context::NAMES,
    kanban_db_default_assignee::NAMES,
    kanban_db_dispatch::NAMES,
    kanban_db_graph::NAMES,
    kanban_db_notify::NAMES,
    kanban_db_project_link::NAMES,
    kanban_db_respawn_guard::NAMES,
    kanban_db_schedule::NAMES,
    kanban_db_workspace::NAMES,
    kanban_decompose::NAMES,
    kanban_diagnostics::NAMES,
    kanban_notify_thread::NAMES,
    kanban_ops::NAMES,
    kanban_output::NAMES,
    kanban_owner_recovery::NAMES,
    kanban_parser::NAMES,
    kanban_pr_acceptance::NAMES,
    kanban_pr_acceptance_store::NAMES,
    kanban_resume_guard::NAMES,
    kanban_specify::NAMES,
    kanban_swarm::NAMES,
    kanban_transfer::NAMES,
    kanban_worker_env::NAMES,
    kanban_worker_log::NAMES,
    kanban_worker_preflight::NAMES,
    kanban_workflow::NAMES,
];
