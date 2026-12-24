//! The names of the gateway that the Python program has from Rust.
//!
//! The agent, the tools and the plugins import modules of the gateway. Most functions there only work on their
//! arguments or read a file, so the Python ones do the same work without a question. These lists have the others.
//! `test-kit/hermes` is the source: all names of the gateway that a module outside of it imports, and the state that
//! each of them reads.

/// Functions that need what only the running gateway knows, such as the timed jobs that run now. In Python they ask
/// Rust, when Rust has them.
pub(crate) const ASK: &[&str] = &[
    "cron.delivery_queue:claim_next",
    "cron.delivery_queue:drain",
    "cron.delivery_queue:recover_abandoned",
    "cron.executions:adopt_claimed_execution",
    "cron.executions:create_execution",
    "cron.executions:execution_owner_live",
    "cron.executions:finish_execution",
    "cron.executions:give_up_execution",
    "cron.executions:mark_execution_handoff_pending",
    "cron.executions:mark_execution_running",
    "cron.executions:record_missed_occurrences",
    "cron.executions:recover_interrupted_executions",
    "cron.executions:set_execution_occurrence",
    "cron.executions:terminalize_dead_owner",
    "cron.executions:touch_execution_progress",
    "cron.scheduler:get_inflight_guard_stats",
    "cron.scheduler:get_restart_wait_cron_counts",
    "cron.scheduler:get_running_job_details",
    "cron.scheduler:get_running_job_ids",
    "cron.scheduler:get_wedged_job_ids",
    "cron.scheduler:is_job_running",
    "cron.scheduler:mark_running_jobs_interrupted",
    "cron.scheduler:release_running_job",
    "cron.scheduler:run_one_job",
    "cron.scheduler:try_register_running_job",
    "cron.scheduler_ownership:register_ticked_homes",
    "cron.scheduler_ownership:serves_profile",
    "cron.scheduler_ownership:ticked_homes",
    "cron.scheduler_tick:tick",
    "cron.store_health:degraded_records",
    "cron.store_health:note_unwritable",
    "cron.store_health:note_writable",
    "cron.store_health:outage_covers",
    "gateway.code_skew:detect_code_skew",
    "gateway.host_rendezvous:owns_host_lock",
    "gateway.run:_gateway_runner_ref",
    "gateway.runtime_ownership:exclusive_maintenance",
    "gateway.runtime_ownership:held_by_this_process",
    "gateway.runtime_ownership:live_runtime_owner",
    "gateway.session_cron:deliver_to_local_chat",
    "gateway.session_cron:operation",
    "gateway.session_cron:owner_for_home",
    "gateway.session_finite:hold_for_finite_turn",
    "gateway.session_ingress_media:release_unheld_media",
    "gateway.session_presence:active_clients",
    "gateway.session_presence:viewers",
    "gateway.status:acquire_gateway_runtime_lock",
    "gateway.status:flush_runtime_status",
    "gateway.status:owns_gateway_runtime_lock",
    "gateway.status:publish_runtime_status",
    "gateway.status:release_gateway_runtime_lock",
    "gateway.status:remove_pid_file",
    "gateway.status:write_runtime_status",
];

/// Objects of modules. In Python they are stand-ins for the ones of Rust.
pub(crate) const STATE: &[&str] = &[
    "cron.scheduler_liveness:owner_progress",
    "gateway.platform_registry:platform_registry",
    "gateway.runtime_ownership:process_ownership",
];

/// Objects that Hermes compares with `is`.
pub(crate) const MARKS: &[&str] = &[
    "gateway.run:_AGENT_PENDING_SENTINEL",
    "gateway.run_adapters:_UNSET",
    "gateway.run_common:_UNSET",
    "gateway.session_context:_UNSET",
    "gateway.stream_consumer:_DONE",
    "gateway.stream_consumer:_NEW_SEGMENT",
];

/// The context variables that both programs read: the name that the variable has, the module and the name there.
pub(crate) const VARIABLES: &[(&str, &str)] = &[
    (
        "HERMES_CRON_AUTO_DELIVER_CHAT_ID",
        "gateway.session_context:_CRON_AUTO_DELIVER_CHAT_ID",
    ),
    (
        "HERMES_CRON_AUTO_DELIVER_PLATFORM",
        "gateway.session_context:_CRON_AUTO_DELIVER_PLATFORM",
    ),
    (
        "HERMES_CRON_AUTO_DELIVER_THREAD_ID",
        "gateway.session_context:_CRON_AUTO_DELIVER_THREAD_ID",
    ),
    (
        "HERMES_CRON_SESSION",
        "gateway.session_context:_CRON_SESSION",
    ),
    (
        "HERMES_SESSION_ACTOR_ID",
        "gateway.session_context:_SESSION_ACTOR_ID",
    ),
    (
        "HERMES_SESSION_ACTOR_NAME",
        "gateway.session_context:_SESSION_ACTOR_NAME",
    ),
    (
        "HERMES_SESSION_ASYNC_DELIVERY",
        "gateway.session_context:_SESSION_ASYNC_DELIVERY",
    ),
    (
        "HERMES_SESSION_CHAT_ID",
        "gateway.session_context:_SESSION_CHAT_ID",
    ),
    (
        "HERMES_SESSION_CHAT_NAME",
        "gateway.session_context:_SESSION_CHAT_NAME",
    ),
    (
        "HERMES_SESSION_CHAT_TYPE",
        "gateway.session_context:_SESSION_CHAT_TYPE",
    ),
    (
        "HERMES_SESSION_HISTORY_DELIVERY",
        "gateway.session_context:_SESSION_HISTORY_DELIVERY",
    ),
    ("HERMES_SESSION_ID", "gateway.session_context:_SESSION_ID"),
    ("HERMES_SESSION_KEY", "gateway.session_context:_SESSION_KEY"),
    (
        "HERMES_SESSION_MESSAGE_ID",
        "gateway.session_context:_SESSION_MESSAGE_ID",
    ),
    (
        "HERMES_SESSION_PARENT_CHAT_ID",
        "gateway.session_context:_SESSION_PARENT_CHAT_ID",
    ),
    (
        "HERMES_SESSION_PLATFORM",
        "gateway.session_context:_SESSION_PLATFORM",
    ),
    (
        "HERMES_SESSION_PROFILE",
        "gateway.session_context:_SESSION_PROFILE",
    ),
    (
        "HERMES_SESSION_SCOPE_ID",
        "gateway.session_context:_SESSION_SCOPE_ID",
    ),
    (
        "HERMES_SESSION_SOURCE",
        "gateway.session_context:_SESSION_SOURCE",
    ),
    (
        "HERMES_SESSION_THREAD_ID",
        "gateway.session_context:_SESSION_THREAD_ID",
    ),
    (
        "HERMES_SESSION_TURN_EVENT",
        "gateway.session_context:_SESSION_TURN_EVENT",
    ),
    (
        "HERMES_SESSION_USER_ID",
        "gateway.session_context:_SESSION_USER_ID",
    ),
    (
        "HERMES_SESSION_USER_ID_ALT",
        "gateway.session_context:_SESSION_USER_ID_ALT",
    ),
    (
        "HERMES_SESSION_USER_NAME",
        "gateway.session_context:_SESSION_USER_NAME",
    ),
    (
        "HERMES_UI_SESSION_ID",
        "gateway.session_context:_SESSION_UI_SESSION_ID",
    ),
    ("api_execution", "gateway.session_api_turn:api_execution"),
    ("cron_owner_execution", "gateway.session_cron:_execution"),
    ("finite_holds", "gateway.session_finite:_finite_holds"),
    ("finite_turn", "gateway.session_finite:_finite_turn"),
    (
        "follow_profile_read",
        "gateway.session_policy:_TURN_PROFILE",
    ),
    (
        "hermes_launched_turn",
        "gateway.session_finite:_hermes_launched_turn",
    ),
    (
        "hosted_room_execution_policy",
        "gateway.hosted_room_execution_policy:_CURRENT_POLICY",
    ),
    (
        "hosted_room_profile_routed",
        "gateway.hosted_room_execution_policy:_PROFILE_ROUTED",
    ),
    (
        "local_session_policy",
        "gateway.session_policy:_ACTIVE_POLICY",
    ),
    (
        "plugin_message_live_source",
        "gateway.plugin_messages:_LIVE_SOURCE",
    ),
    (
        "_listen_override",
        "gateway.webapp_listener:_LISTEN_OVERRIDE",
    ),
    ("surface_turn", "gateway.session_surface:_surface_turn"),
    ("unattended_turn", "gateway.session_finite:_unattended_turn"),
    ("viewer_turn", "gateway.session_ingress:viewer_turn"),
    // The ones of the helpers that both programs have.
    (
        "session_auxiliary",
        "agent.auxiliary_task_config:_SESSION_AUXILIARY",
    ),
    (
        "hermes_delegated_child_context",
        "agent.delegation_context:_DELEGATED_CHILD_CONTEXT",
    ),
    (
        "hermes_delegation_id",
        "agent.delegation_context:_DELEGATION_ID",
    ),
    (
        "hermes_non_dispatcher_owned_context",
        "agent.delegation_context:_NON_DISPATCHER_OWNED_CONTEXT",
    ),
    (
        "hermes_current_turn_token",
        "agent.message_metadata:_CURRENT_TURN_TOKEN",
    ),
    (
        "muted_notification_surface",
        "agent.notification_presentation:_muted_surface",
    ),
    ("session_client_env", "agent.session_client_env:_BOUND"),
    (
        "session_worktrees_calling_agent",
        "agent.session_worktrees:_calling_agent",
    ),
    ("turn_trace", "agent.stream_diag:TURN_TRACE"),
    ("hermes_cron_execution", "cron.execution_identity:_CURRENT"),
    ("cron_store_override", "cron.jobs:_cron_store_override"),
    ("self_removal_delivery", "cron.jobs:_self_removal_delivery"),
    (
        "refuse_restart_wait",
        "hermes_cli.gateway_client:_REFUSE_RESTART_WAIT",
    ),
    (
        "hermes_kanban_current_board_override",
        "hermes_cli.kanban_db:_CURRENT_BOARD_OVERRIDE",
    ),
    (
        "hermes_kanban_pin_first_board_resolution",
        "hermes_cli.kanban_db:_PIN_FIRST_BOARD_RESOLUTION",
    ),
    (
        "hermes_extension_install_origin",
        "hermes_cli.observability.shared_metrics.install_origin:_ORIGIN",
    ),
    (
        "hermes_plugin_discovery_suppressed",
        "hermes_cli.plugins_discovery:_discovery_suppressed",
    ),
    (
        "update_receipt_current",
        "hermes_cli.update_receipt:_current",
    ),
    (
        "update_receipt_scope_terminal",
        "hermes_cli.update_receipt:_scope_terminal",
    ),
    ("HERMES_SESSION_CWD", "agent.runtime_cwd:_SESSION_CWD"),
    (
        "_MULTIPLEX_CONTEXT",
        "agent.secret_scope:_MULTIPLEX_CONTEXT",
    ),
    (
        "_LAUNCH_BODY_SCOPE",
        "agent.secret_scope:_LAUNCH_BODY_SCOPE",
    ),
    (
        "config_refuse_locked_omissions",
        "hermes_cli.config_backend:_REFUSE_LOCKED_OMISSIONS",
    ),
    (
        "config_pinned_keys",
        "hermes_cli.config_backend:_PINNED_KEYS",
    ),
    (
        "hermes_staged_environ",
        "hermes_cli.config_env_refs:_STAGED_ENVIRON",
    ),
    ("config_no_backups", "hermes_cli.config_store:_NO_BACKUPS"),
    (
        "hermes_serving_local_desktop",
        "hermes_cli.process_identity:_SERVING_LOCAL_DESKTOP",
    ),
    ("_RESTORING", "hermes_constants:_RESTORING"),
    ("hermes_scope_state", "hermes_scope:_STATE"),
    (
        "_registered_files",
        "terminal_backends.credential_files:_registered_files_var",
    ),
    (
        "terminal_task",
        "terminal_backends.terminal_scope:_TERMINAL_TASK",
    ),
];
