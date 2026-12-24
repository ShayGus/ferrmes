//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: session_rules.activity session_rules.api_payloads utils.atomic_rename session_rules.checkpoints hermes_scope session_rules.hosted_attachments session_rules.hosted_tasks session_rules.onboarding_first_tasks session_rules.recovery session_rules.replay_blocks session_rules.route_entries session_rules.safe_continuation session_rules.session_ids session_rules.surfaces session_rules.tool_outcomes session_rules.tool_result_order session_rules.onboarding_flow session_rules.turn_spans

#![allow(
    unused_assignments,
    unused_parens,
    reason = "a script writes these files, line by line from Python"
)]

mod activity;
mod api_payloads;
mod atomic_rename;
mod checkpoints;
mod hermes_scope;
mod hosted_attachments;
mod hosted_tasks;
mod onboarding_first_tasks;
mod onboarding_flow;
mod recovery;
mod replay_blocks;
mod route_entries;
mod safe_continuation;
mod session_ids;
mod surfaces;
mod tool_outcomes;
mod tool_result_order;
mod turn_spans;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    activity::NAMES,
    api_payloads::NAMES,
    atomic_rename::NAMES,
    checkpoints::NAMES,
    hermes_scope::NAMES,
    hosted_attachments::NAMES,
    hosted_tasks::NAMES,
    onboarding_first_tasks::NAMES,
    onboarding_flow::NAMES,
    recovery::NAMES,
    replay_blocks::NAMES,
    route_entries::NAMES,
    safe_continuation::NAMES,
    session_ids::NAMES,
    surfaces::NAMES,
    tool_outcomes::NAMES,
    tool_result_order::NAMES,
    turn_spans::NAMES,
];
