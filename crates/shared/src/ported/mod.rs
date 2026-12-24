//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod active_sessions;
mod approval_mode;
mod async_utils;
mod auth;
mod auth_external_process;
mod auth_store_paths;
mod booleans;
mod cli_config_load;
mod colors;
mod config_backend;
mod config_backups;
mod config_credential_values;
mod config_effective;
mod config_env_refs;
mod config_env_routing;
mod config_home;
mod config_issues;
mod config_key_notices;
mod config_language;
mod config_migrations;
mod config_provider_env;
mod config_providers;
mod config_route_guard;
mod config_runtime_keys;
mod config_schema;
mod config_secret_display;
mod config_secret_refs;
mod config_section_guard;
mod config_set_scalars;
mod config_show;
mod config_store;
mod config_strict_read;
mod config_version_stamp;
mod config_worker_save;
mod credential_files;
mod deadline;
mod declaration;
mod default_soul;
mod dotenv_parser;
mod early_recovery;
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
mod gateway_command_errors;
mod gateway_launchd_runtime;
mod gateway_lifecycle_guards;
mod gateway_lock_repair;
mod gateway_migrate;
mod gateway_migrate_guards;
mod gateway_multiplex_mode;
mod gateway_multiplex_s6;
mod gateway_multiplex_served;
mod gateway_runtime;
mod gateway_runtime_attach;
mod gateway_runtime_discovery;
mod gateway_runtime_multiplex;
mod gateway_runtime_progress;
mod gateway_runtime_replace;
mod gateway_runtime_service;
mod gateway_runtime_start;
mod gateway_service_owner;
mod gateway_service_writes;
mod gateway_systemd_unit_text;
mod gateway_windows;
mod hermes_cli_config;
mod hermes_cli_process_identity;
mod hermes_constants;
mod hermes_constants_scratch;
mod hermes_constants_scratch_detach;
mod hermes_dir_acl;
mod hermes_logging;
mod hermes_startup_watchdog;
mod hermes_state_loop_guard;
mod hermes_yaml;
mod home_data_layout;
mod home_layout;
mod host_facts;
mod host_runtime;
mod hosted_scope;
mod i18n;
mod install_identity;
mod interrupt_compat;
mod isolated_scope;
mod lifecycle;
mod local;
mod local_env_policy;
mod local_pythonpath;
mod local_runtime_processes;
mod main_container;
mod managed_scope;
mod moa_config;
mod monitoring_cron_health;
mod monitoring_gateway_health;
mod monitoring_gateway_health_export;
mod monitoring_memory_health;
mod observability_shared_metrics_disabled;
mod path_utils;
mod paths;
mod plugin_secret_env;
mod plugins_discovery;
mod process_identity;
mod profile_channels;
mod profiles;
mod profiles_cache;
mod profiles_remove;
mod profiles_run_elsewhere;
mod proxy_bypass;
mod reasoning_persistent;
mod redact;
mod redact_control_split;
mod redact_db_url;
mod redact_headers;
mod redact_spaced_cfg;
mod resolver_app;
mod resolver_core;
mod resolver_git;
mod resource_limits;
mod retry_utils;
mod runtime_cwd;
mod runtime_readiness;
mod runtime_scope;
mod runtime_state;
mod secret_snapshot;
mod security_advisories;
mod security_audit_startup;
mod service_manager;
mod session_keys;
mod startup_fast;
mod status_report;
mod storage_errors;
mod storage_limits;
mod storage_space;
mod storage_user_copy;
mod subprocess_compat;
mod terminal_backends_config;
mod terminal_env;
mod terminal_notify;
mod terminal_scope;
mod text;
mod timefmt;
mod update_channel;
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
    auth::NAMES,
    auth_external_process::NAMES,
    auth_store_paths::NAMES,
    booleans::NAMES,
    cli_config_load::NAMES,
    colors::NAMES,
    config_backend::NAMES,
    config_backups::NAMES,
    config_credential_values::NAMES,
    config_effective::NAMES,
    config_env_refs::NAMES,
    config_env_routing::NAMES,
    config_home::NAMES,
    config_issues::NAMES,
    config_key_notices::NAMES,
    config_language::NAMES,
    config_migrations::NAMES,
    config_provider_env::NAMES,
    config_providers::NAMES,
    config_route_guard::NAMES,
    config_runtime_keys::NAMES,
    config_schema::NAMES,
    config_secret_display::NAMES,
    config_secret_refs::NAMES,
    config_section_guard::NAMES,
    config_set_scalars::NAMES,
    config_show::NAMES,
    config_store::NAMES,
    config_strict_read::NAMES,
    config_version_stamp::NAMES,
    config_worker_save::NAMES,
    credential_files::NAMES,
    deadline::NAMES,
    declaration::NAMES,
    default_soul::NAMES,
    dotenv_parser::NAMES,
    early_recovery::NAMES,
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
    gateway_command_errors::NAMES,
    gateway_launchd_runtime::NAMES,
    gateway_lifecycle_guards::NAMES,
    gateway_lock_repair::NAMES,
    gateway_migrate::NAMES,
    gateway_migrate_guards::NAMES,
    gateway_multiplex_mode::NAMES,
    gateway_multiplex_s6::NAMES,
    gateway_multiplex_served::NAMES,
    gateway_runtime::NAMES,
    gateway_runtime_attach::NAMES,
    gateway_runtime_discovery::NAMES,
    gateway_runtime_multiplex::NAMES,
    gateway_runtime_progress::NAMES,
    gateway_runtime_replace::NAMES,
    gateway_runtime_service::NAMES,
    gateway_runtime_start::NAMES,
    gateway_service_owner::NAMES,
    gateway_service_writes::NAMES,
    gateway_systemd_unit_text::NAMES,
    gateway_windows::NAMES,
    hermes_cli_config::NAMES,
    hermes_cli_process_identity::NAMES,
    hermes_constants::NAMES,
    hermes_constants_scratch::NAMES,
    hermes_constants_scratch_detach::NAMES,
    hermes_dir_acl::NAMES,
    hermes_logging::NAMES,
    hermes_startup_watchdog::NAMES,
    hermes_state_loop_guard::NAMES,
    hermes_yaml::NAMES,
    home_data_layout::NAMES,
    home_layout::NAMES,
    host_facts::NAMES,
    host_runtime::NAMES,
    hosted_scope::NAMES,
    i18n::NAMES,
    install_identity::NAMES,
    interrupt_compat::NAMES,
    isolated_scope::NAMES,
    lifecycle::NAMES,
    local::NAMES,
    local_env_policy::NAMES,
    local_pythonpath::NAMES,
    local_runtime_processes::NAMES,
    main_container::NAMES,
    managed_scope::NAMES,
    moa_config::NAMES,
    monitoring_cron_health::NAMES,
    monitoring_gateway_health::NAMES,
    monitoring_gateway_health_export::NAMES,
    monitoring_memory_health::NAMES,
    observability_shared_metrics_disabled::NAMES,
    path_utils::NAMES,
    paths::NAMES,
    plugin_secret_env::NAMES,
    plugins_discovery::NAMES,
    process_identity::NAMES,
    profile_channels::NAMES,
    profiles::NAMES,
    profiles_cache::NAMES,
    profiles_remove::NAMES,
    profiles_run_elsewhere::NAMES,
    proxy_bypass::NAMES,
    reasoning_persistent::NAMES,
    redact::NAMES,
    redact_control_split::NAMES,
    redact_db_url::NAMES,
    redact_headers::NAMES,
    redact_spaced_cfg::NAMES,
    resolver_app::NAMES,
    resolver_core::NAMES,
    resolver_git::NAMES,
    resource_limits::NAMES,
    retry_utils::NAMES,
    runtime_cwd::NAMES,
    runtime_readiness::NAMES,
    runtime_scope::NAMES,
    runtime_state::NAMES,
    secret_snapshot::NAMES,
    security_advisories::NAMES,
    security_audit_startup::NAMES,
    service_manager::NAMES,
    session_keys::NAMES,
    startup_fast::NAMES,
    status_report::NAMES,
    storage_errors::NAMES,
    storage_limits::NAMES,
    storage_space::NAMES,
    storage_user_copy::NAMES,
    subprocess_compat::NAMES,
    terminal_backends_config::NAMES,
    terminal_env::NAMES,
    terminal_notify::NAMES,
    terminal_scope::NAMES,
    text::NAMES,
    timefmt::NAMES,
    update_channel::NAMES,
    update_lock::NAMES,
    update_proxy_env::NAMES,
    urls::NAMES,
    version_info::NAMES,
];
