//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: agent.async_utils agent.deadline agent.file_safety agent.i18n agent.interrupt_compat agent.monitoring.cron_health agent.monitoring.gateway_health agent.monitoring.gateway_health_export agent.monitoring.memory_health agent.proxy_bypass agent.redact agent.redact_control_split agent.redact_db_url agent.redact_headers agent.redact_spaced_cfg agent.retry_utils agent.runtime_cwd agent.runtime_scope hermes_cli._early_recovery hermes_cli._startup_fast hermes_cli._subprocess_compat hermes_cli.active_sessions hermes_cli.approval_mode hermes_cli.auth hermes_cli.auth_external_process hermes_cli.auth_store_paths hermes_cli.cli_config_load hermes_cli.colors hermes_cli.config hermes_cli.config_backend hermes_cli.config_backups hermes_cli.config_credential_values hermes_cli.config_effective hermes_cli.config_env_refs hermes_cli.config_env_routing hermes_cli.config_home hermes_cli.config_issues hermes_cli.config_key_notices hermes_cli.config_language hermes_cli.config_migrations hermes_cli.config_provider_env hermes_cli.config_providers hermes_cli.config_route_guard hermes_cli.config_runtime_keys hermes_cli.config_schema hermes_cli.config_secret_display hermes_cli.config_secret_refs hermes_cli.config_section_guard hermes_cli.config_set_scalars hermes_cli.config_show hermes_cli.config_store hermes_cli.config_strict_read hermes_cli.config_version_stamp hermes_cli.config_worker_save hermes_cli.default_soul hermes_cli.dotenv_parser hermes_cli.env_loader hermes_cli.gateway hermes_cli.gateway_client hermes_cli.gateway_command_errors hermes_cli.gateway_launchd_runtime hermes_cli.gateway_lifecycle_guards hermes_cli.gateway_lock_repair hermes_cli.gateway_migrate hermes_cli.gateway_migrate_guards hermes_cli.gateway_multiplex_mode hermes_cli.gateway_multiplex_s6 hermes_cli.gateway_multiplex_served hermes_cli.gateway_runtime hermes_cli.gateway_runtime_attach hermes_cli.gateway_runtime_discovery hermes_cli.gateway_runtime_multiplex hermes_cli.gateway_runtime_progress hermes_cli.gateway_runtime_replace hermes_cli.gateway_runtime_service hermes_cli.gateway_runtime_start hermes_cli.gateway_service_owner hermes_cli.gateway_service_writes hermes_cli.gateway_systemd_unit_text hermes_cli.gateway_windows hermes_cli.home_data_layout hermes_cli.home_layout hermes_cli.install_identity hermes_cli.isolated_scope hermes_cli.lifecycle hermes_cli.local_runtime.processes hermes_cli.main_container hermes_cli.managed_scope hermes_cli.moa_config hermes_cli.observability.shared_metrics_disabled hermes_cli.plugins_discovery hermes_cli.process_identity hermes_cli.profile_channels hermes_cli.profiles hermes_cli.profiles_cache hermes_cli.profiles_remove hermes_cli.profiles_run_elsewhere hermes_cli.reasoning_persistent hermes_cli.resource_limits hermes_cli.runtime_readiness hermes_cli.runtime_state hermes_cli.secret_snapshot hermes_cli.security_advisories hermes_cli.security_audit_startup hermes_cli.service_manager hermes_cli.status_report hermes_cli.terminal_env hermes_cli.terminal_notify hermes_cli.timefmt hermes_cli.update_channel hermes_cli.update_lock hermes_cli.update_proxy_env hermes_cli.version_info hermes_constants hermes_constants_scratch hermes_constants_scratch_detach hermes_dir_acl hermes_logging hermes_platform.declaration hermes_platform.host.facts hermes_platform.host.runtime hermes_platform.resolver.app hermes_platform.resolver.core hermes_platform.resolver.git hermes_startup_watchdog hermes_state_loop_guard hermes_yaml pm.environments_adopt pm.extras pm.filesystem pm.paths process_identity session_keys storage_errors storage_limits storage_space storage_user_copy terminal_backends.config terminal_backends.credential_files terminal_backends.env_passthrough terminal_backends.hosted_scope terminal_backends.local terminal_backends.local_env_policy terminal_backends.local_pythonpath terminal_backends.path_utils terminal_backends.plugin_secret_env terminal_backends.terminal_scope utils.booleans utils.env utils.files utils.text utils.urls ruamel.yaml.main ruamel.yaml.scanner ruamel.yaml.reader ruamel.yaml.parser ruamel.yaml.composer ruamel.yaml.constructor ruamel.yaml.representer ruamel.yaml.serializer ruamel.yaml.emitter ruamel.yaml.resolver ruamel.yaml.comments ruamel.yaml.scalarstring ruamel.yaml.scalarint ruamel.yaml.scalarfloat ruamel.yaml.scalarbool ruamel.yaml.nodes ruamel.yaml.tokens ruamel.yaml.events ruamel.yaml.error ruamel.yaml.compat ruamel.yaml.tag ruamel.yaml.anchor ruamel.yaml.mergevalue ruamel.yaml.timestamp ruamel.yaml.util ruamel.yaml.docinfo ruamel.yaml.loader ruamel.yaml.dumper agent.safe_worker_policy agent.runtime_self_protection agent.redact_credential_stores agent.fast_mode hermes_cli.route_identity hermes_cli.dashboard_procs hermes_cli.gateway_setup_service hermes_cli.setup_hidden_env hermes_cli.profile_identity hermes_cli.providers hermes_cli.gateway_service_owner utils.path_safety hermes_cli.toolset_scope hermes_cli.url_utils hermes_cli.fs_utils agent.errors hermes_cli.gateway_ld_library_path hermes_cli.steward hermes_platform.host

#![allow(
    unused_assignments,
    unused_mut,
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
mod dashboard_procs;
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
mod fast_mode;
mod file_safety;
mod files;
mod filesystem;
mod fs_utils;
mod gateway;
mod gateway_client;
mod gateway_command_errors;
mod gateway_launchd_runtime;
mod gateway_ld_library_path;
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
mod gateway_service_writes;
mod gateway_setup_service;
mod gateway_systemd_unit_text;
mod gateway_windows;
mod hermes_cli_config;
mod hermes_cli_gateway_service_owner;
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
mod path_safety;
mod path_utils;
mod paths;
mod plugin_secret_env;
mod plugins_discovery;
mod process_identity;
mod profile_channels;
mod profile_identity;
mod profiles;
mod profiles_cache;
mod profiles_remove;
mod profiles_run_elsewhere;
mod providers;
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
mod route_identity;
mod runtime_cwd;
mod runtime_readiness;
mod runtime_scope;
mod runtime_self_protection;
mod runtime_state;
mod safe_worker_policy;
mod secret_snapshot;
mod security_advisories;
mod security_audit_startup;
mod service_manager;
mod session_keys;
mod setup_hidden_env;
mod startup_fast;
mod status_report;
mod steward;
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
mod toolset_scope;
mod update_channel;
mod update_lock;
mod update_proxy_env;
mod url_utils;
mod urls;
mod version_info;
mod yaml_anchor;
mod yaml_comments;
mod yaml_compat;
mod yaml_composer;
mod yaml_constructor;
mod yaml_docinfo;
mod yaml_dumper;
mod yaml_emitter;
mod yaml_error;
mod yaml_events;
mod yaml_loader;
mod yaml_main;
mod yaml_mergevalue;
mod yaml_nodes;
mod yaml_parser;
mod yaml_reader;
mod yaml_representer;
mod yaml_resolver;
mod yaml_scalarbool;
mod yaml_scalarfloat;
mod yaml_scalarint;
mod yaml_scalarstring;
mod yaml_scanner;
mod yaml_serializer;
mod yaml_tag;
mod yaml_timestamp;
mod yaml_tokens;
mod yaml_util;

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
    dashboard_procs::NAMES,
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
    fast_mode::NAMES,
    file_safety::NAMES,
    files::NAMES,
    filesystem::NAMES,
    fs_utils::NAMES,
    gateway::NAMES,
    gateway_client::NAMES,
    gateway_command_errors::NAMES,
    gateway_launchd_runtime::NAMES,
    gateway_ld_library_path::NAMES,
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
    gateway_service_writes::NAMES,
    gateway_setup_service::NAMES,
    gateway_systemd_unit_text::NAMES,
    gateway_windows::NAMES,
    hermes_cli_config::NAMES,
    hermes_cli_gateway_service_owner::NAMES,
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
    path_safety::NAMES,
    path_utils::NAMES,
    paths::NAMES,
    plugin_secret_env::NAMES,
    plugins_discovery::NAMES,
    process_identity::NAMES,
    profile_channels::NAMES,
    profile_identity::NAMES,
    profiles::NAMES,
    profiles_cache::NAMES,
    profiles_remove::NAMES,
    profiles_run_elsewhere::NAMES,
    providers::NAMES,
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
    route_identity::NAMES,
    runtime_cwd::NAMES,
    runtime_readiness::NAMES,
    runtime_scope::NAMES,
    runtime_self_protection::NAMES,
    runtime_state::NAMES,
    safe_worker_policy::NAMES,
    secret_snapshot::NAMES,
    security_advisories::NAMES,
    security_audit_startup::NAMES,
    service_manager::NAMES,
    session_keys::NAMES,
    setup_hidden_env::NAMES,
    startup_fast::NAMES,
    status_report::NAMES,
    steward::NAMES,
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
    toolset_scope::NAMES,
    update_channel::NAMES,
    update_lock::NAMES,
    update_proxy_env::NAMES,
    url_utils::NAMES,
    urls::NAMES,
    version_info::NAMES,
    yaml_anchor::NAMES,
    yaml_comments::NAMES,
    yaml_compat::NAMES,
    yaml_composer::NAMES,
    yaml_constructor::NAMES,
    yaml_docinfo::NAMES,
    yaml_dumper::NAMES,
    yaml_emitter::NAMES,
    yaml_error::NAMES,
    yaml_events::NAMES,
    yaml_loader::NAMES,
    yaml_main::NAMES,
    yaml_mergevalue::NAMES,
    yaml_nodes::NAMES,
    yaml_parser::NAMES,
    yaml_reader::NAMES,
    yaml_representer::NAMES,
    yaml_resolver::NAMES,
    yaml_scalarbool::NAMES,
    yaml_scalarfloat::NAMES,
    yaml_scalarint::NAMES,
    yaml_scalarstring::NAMES,
    yaml_scanner::NAMES,
    yaml_serializer::NAMES,
    yaml_tag::NAMES,
    yaml_timestamp::NAMES,
    yaml_tokens::NAMES,
    yaml_util::NAMES,
];
