//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: --asked agent.battery agent.delegation_context agent.interpreter_shutdown agent.monitoring.cron_health agent.outbound_webhooks agent.pet.constants agent.pet.manifest agent.pet.render agent.pet.store agent.session_worktrees agent.shell_hooks.spec agent.shell_hooks.wire approval.detection.shell_heredoc approval.threat_patterns hermes_cli.anon_auth hermes_cli.blueprint_cmd hermes_cli.catalog_platform_listing hermes_cli.catalog_platforms hermes_cli.cli_commands_mixin hermes_cli.cli_commands_session_tools hermes_cli.cli_cron_lines hermes_cli.cli_info_lines hermes_cli.config_version_stamp hermes_cli.cron hermes_cli.default_plugins hermes_cli.fallback_config hermes_cli.gitlock hermes_cli.memory_provider_migration hermes_cli.models_validate hermes_cli.observability.shared_metrics.delivery hermes_cli.observability.shared_metrics.install_origin hermes_cli.observability.shared_metrics.store hermes_cli.observability.shared_metrics.tasks hermes_cli.observability.shared_metrics_busy hermes_cli.observability.shared_metrics_catalog hermes_cli.observability.shared_metrics_contract hermes_cli.observability.shared_metrics_drift hermes_cli.observability.shared_metrics_events hermes_cli.observability.shared_metrics_gateway hermes_cli.observability.shared_metrics_install_run hermes_cli.observability.shared_metrics_model hermes_cli.observability.shared_metrics_process hermes_cli.observability.shared_metrics_send_config hermes_cli.observability.shared_metrics_sender hermes_cli.observability.shared_metrics_setup hermes_cli.observability.shared_metrics_startup hermes_cli.observability.shared_metrics_update hermes_cli.pets hermes_cli.plugin_catalog hermes_cli.plugin_identity hermes_cli.plugins_cmd_install hermes_cli.plugins_discovery hermes_cli.projects_db hermes_cli.prune_advisor hermes_cli.runtime_state hermes_cli.steward hermes_cli.suggestions_cmd hermes_cli.update_receipt hermes_cli.worktree_archive hermes_cli.worktree_gc hermes_cli.worktree_ops hermes_cli.worktree_registry hermes_cli.worktree_retention hermes_cli.worktree_sweep utils.url_safety

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod anon_auth;
mod battery;
mod blueprint_cmd;
mod catalog_platform_listing;
mod catalog_platforms;
mod cli_commands_mixin;
mod cli_commands_session_tools;
mod cli_cron_lines;
mod cli_info_lines;
mod config_version_stamp;
mod cron;
mod default_plugins;
mod delegation_context;
mod detection_shell_heredoc;
mod fallback_config;
mod gitlock;
mod interpreter_shutdown;
mod memory_provider_migration;
mod models_validate;
mod monitoring_cron_health;
mod observability_shared_metrics_busy;
mod observability_shared_metrics_catalog;
mod observability_shared_metrics_contract;
mod observability_shared_metrics_delivery;
mod observability_shared_metrics_drift;
mod observability_shared_metrics_events;
mod observability_shared_metrics_gateway;
mod observability_shared_metrics_install_origin;
mod observability_shared_metrics_install_run;
mod observability_shared_metrics_model;
mod observability_shared_metrics_process;
mod observability_shared_metrics_send_config;
mod observability_shared_metrics_sender;
mod observability_shared_metrics_setup;
mod observability_shared_metrics_startup;
mod observability_shared_metrics_store;
mod observability_shared_metrics_tasks;
mod observability_shared_metrics_update;
mod outbound_webhooks;
mod pet_constants;
mod pet_manifest;
mod pet_render;
mod pet_store;
mod pets;
mod plugin_catalog;
mod plugin_identity;
mod plugins_cmd_install;
mod plugins_discovery;
mod projects_db;
mod prune_advisor;
mod runtime_state;
mod session_worktrees;
mod shell_hooks_spec;
mod shell_hooks_wire;
mod steward;
mod suggestions_cmd;
mod threat_patterns;
mod update_receipt;
mod url_safety;
mod worktree_archive;
mod worktree_gc;
mod worktree_ops;
mod worktree_registry;
mod worktree_retention;
mod worktree_sweep;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    anon_auth::NAMES,
    battery::NAMES,
    blueprint_cmd::NAMES,
    catalog_platform_listing::NAMES,
    catalog_platforms::NAMES,
    cli_commands_mixin::NAMES,
    cli_commands_session_tools::NAMES,
    cli_cron_lines::NAMES,
    cli_info_lines::NAMES,
    config_version_stamp::NAMES,
    cron::NAMES,
    default_plugins::NAMES,
    delegation_context::NAMES,
    detection_shell_heredoc::NAMES,
    fallback_config::NAMES,
    gitlock::NAMES,
    interpreter_shutdown::NAMES,
    memory_provider_migration::NAMES,
    models_validate::NAMES,
    monitoring_cron_health::NAMES,
    observability_shared_metrics_busy::NAMES,
    observability_shared_metrics_catalog::NAMES,
    observability_shared_metrics_contract::NAMES,
    observability_shared_metrics_delivery::NAMES,
    observability_shared_metrics_drift::NAMES,
    observability_shared_metrics_events::NAMES,
    observability_shared_metrics_gateway::NAMES,
    observability_shared_metrics_install_origin::NAMES,
    observability_shared_metrics_install_run::NAMES,
    observability_shared_metrics_model::NAMES,
    observability_shared_metrics_process::NAMES,
    observability_shared_metrics_send_config::NAMES,
    observability_shared_metrics_sender::NAMES,
    observability_shared_metrics_setup::NAMES,
    observability_shared_metrics_startup::NAMES,
    observability_shared_metrics_store::NAMES,
    observability_shared_metrics_tasks::NAMES,
    observability_shared_metrics_update::NAMES,
    outbound_webhooks::NAMES,
    pet_constants::NAMES,
    pet_manifest::NAMES,
    pet_render::NAMES,
    pet_store::NAMES,
    pets::NAMES,
    plugin_catalog::NAMES,
    plugin_identity::NAMES,
    plugins_cmd_install::NAMES,
    plugins_discovery::NAMES,
    projects_db::NAMES,
    prune_advisor::NAMES,
    runtime_state::NAMES,
    session_worktrees::NAMES,
    shell_hooks_spec::NAMES,
    shell_hooks_wire::NAMES,
    steward::NAMES,
    suggestions_cmd::NAMES,
    threat_patterns::NAMES,
    update_receipt::NAMES,
    url_safety::NAMES,
    worktree_archive::NAMES,
    worktree_gc::NAMES,
    worktree_ops::NAMES,
    worktree_registry::NAMES,
    worktree_retention::NAMES,
    worktree_sweep::NAMES,
];
