//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: agent.async_utils agent.deadline agent.file_safety agent.i18n agent.interrupt_compat agent.monitoring.gateway_health agent.monitoring.gateway_health_export agent.proxy_bypass agent.redact agent.retry_utils agent.runtime_cwd agent.runtime_scope hermes_cli._startup_fast hermes_cli._subprocess_compat hermes_cli.active_sessions hermes_cli.approval_mode hermes_cli.cli_config_load hermes_cli.config hermes_cli.config_backend hermes_cli.config_effective hermes_cli.config_providers hermes_cli.config_schema hermes_cli.config_secret_display hermes_cli.config_store hermes_cli.env_loader hermes_cli.gateway hermes_cli.gateway_client hermes_cli.gateway_lock_repair hermes_cli.gateway_migrate hermes_cli.gateway_migrate_guards hermes_cli.gateway_multiplex_mode hermes_cli.gateway_multiplex_served hermes_cli.gateway_runtime hermes_cli.gateway_runtime_attach hermes_cli.gateway_runtime_discovery hermes_cli.gateway_runtime_multiplex hermes_cli.install_identity hermes_cli.isolated_scope hermes_cli.lifecycle hermes_cli.managed_scope hermes_cli.process_identity hermes_cli.profile_channels hermes_cli.profiles hermes_cli.profiles_run_elsewhere hermes_cli.reasoning_persistent hermes_cli.resource_limits hermes_cli.runtime_readiness hermes_cli.secret_snapshot hermes_cli.security_advisories hermes_cli.security_audit_startup hermes_cli.status_report hermes_cli.timefmt hermes_cli.update_lock hermes_cli.update_proxy_env hermes_cli.version_info hermes_constants hermes_dir_acl hermes_logging hermes_platform.declaration hermes_platform.host.facts hermes_platform.resolver.core hermes_platform.resolver.git hermes_startup_watchdog hermes_state_loop_guard hermes_yaml pm.environments_adopt pm.extras pm.filesystem pm.paths process_identity session_keys storage_errors storage_limits storage_space storage_user_copy terminal_backends.config terminal_backends.credential_files terminal_backends.env_passthrough terminal_backends.hosted_scope terminal_backends.local terminal_backends.local_env_policy terminal_backends.path_utils terminal_backends.terminal_scope utils.env utils.files utils.text utils.urls

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod active_sessions;
mod approval_mode;
mod async_utils;
mod cli_config_load;
mod config_backend;
mod config_effective;
mod config_providers;
mod config_schema;
mod config_secret_display;
mod config_store;
mod credential_files;
mod deadline;
mod declaration;
mod env;
mod env_loader;
mod env_passthrough;
mod environments_adopt;
mod extras;
mod file_safety;
mod files;
mod filesystem;
mod gateway;
mod gateway_client;
mod gateway_lock_repair;
mod gateway_migrate;
mod gateway_migrate_guards;
mod gateway_multiplex_mode;
mod gateway_multiplex_served;
mod gateway_runtime;
mod gateway_runtime_attach;
mod gateway_runtime_discovery;
mod gateway_runtime_multiplex;
mod hermes_cli_config;
mod hermes_cli_process_identity;
mod hermes_constants;
mod hermes_dir_acl;
mod hermes_logging;
mod hermes_startup_watchdog;
mod hermes_state_loop_guard;
mod hermes_yaml;
mod host_facts;
mod hosted_scope;
mod i18n;
mod install_identity;
mod interrupt_compat;
mod isolated_scope;
mod lifecycle;
mod local;
mod local_env_policy;
mod managed_scope;
mod monitoring_gateway_health;
mod monitoring_gateway_health_export;
mod path_utils;
mod paths;
mod process_identity;
mod profile_channels;
mod profiles;
mod profiles_run_elsewhere;
mod proxy_bypass;
mod reasoning_persistent;
mod redact;
mod resolver_core;
mod resolver_git;
mod resource_limits;
mod retry_utils;
mod runtime_cwd;
mod runtime_readiness;
mod runtime_scope;
mod secret_snapshot;
mod security_advisories;
mod security_audit_startup;
mod session_keys;
mod startup_fast;
mod status_report;
mod storage_errors;
mod storage_limits;
mod storage_space;
mod storage_user_copy;
mod subprocess_compat;
mod terminal_backends_config;
mod terminal_scope;
mod text;
mod update_lock;
mod update_proxy_env;
mod urls;
mod version_info;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    active_sessions::NAMES,
    approval_mode::NAMES,
    async_utils::NAMES,
    cli_config_load::NAMES,
    config_backend::NAMES,
    config_effective::NAMES,
    config_providers::NAMES,
    config_schema::NAMES,
    config_secret_display::NAMES,
    config_store::NAMES,
    credential_files::NAMES,
    deadline::NAMES,
    declaration::NAMES,
    env::NAMES,
    env_loader::NAMES,
    env_passthrough::NAMES,
    environments_adopt::NAMES,
    extras::NAMES,
    file_safety::NAMES,
    files::NAMES,
    filesystem::NAMES,
    gateway::NAMES,
    gateway_client::NAMES,
    gateway_lock_repair::NAMES,
    gateway_migrate::NAMES,
    gateway_migrate_guards::NAMES,
    gateway_multiplex_mode::NAMES,
    gateway_multiplex_served::NAMES,
    gateway_runtime::NAMES,
    gateway_runtime_attach::NAMES,
    gateway_runtime_discovery::NAMES,
    gateway_runtime_multiplex::NAMES,
    hermes_cli_config::NAMES,
    hermes_cli_process_identity::NAMES,
    hermes_constants::NAMES,
    hermes_dir_acl::NAMES,
    hermes_logging::NAMES,
    hermes_startup_watchdog::NAMES,
    hermes_state_loop_guard::NAMES,
    hermes_yaml::NAMES,
    host_facts::NAMES,
    hosted_scope::NAMES,
    i18n::NAMES,
    install_identity::NAMES,
    interrupt_compat::NAMES,
    isolated_scope::NAMES,
    lifecycle::NAMES,
    local::NAMES,
    local_env_policy::NAMES,
    managed_scope::NAMES,
    monitoring_gateway_health::NAMES,
    monitoring_gateway_health_export::NAMES,
    path_utils::NAMES,
    paths::NAMES,
    process_identity::NAMES,
    profile_channels::NAMES,
    profiles::NAMES,
    profiles_run_elsewhere::NAMES,
    proxy_bypass::NAMES,
    reasoning_persistent::NAMES,
    redact::NAMES,
    resolver_core::NAMES,
    resolver_git::NAMES,
    resource_limits::NAMES,
    retry_utils::NAMES,
    runtime_cwd::NAMES,
    runtime_readiness::NAMES,
    runtime_scope::NAMES,
    secret_snapshot::NAMES,
    security_advisories::NAMES,
    security_audit_startup::NAMES,
    session_keys::NAMES,
    startup_fast::NAMES,
    status_report::NAMES,
    storage_errors::NAMES,
    storage_limits::NAMES,
    storage_space::NAMES,
    storage_user_copy::NAMES,
    subprocess_compat::NAMES,
    terminal_backends_config::NAMES,
    terminal_scope::NAMES,
    text::NAMES,
    update_lock::NAMES,
    update_proxy_env::NAMES,
    urls::NAMES,
    version_info::NAMES,
];
