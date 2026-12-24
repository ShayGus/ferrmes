//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: --behind spare

#![allow(
    unused_assignments,
    unused_mut,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod authz_mixin;
mod bot_chat_legacy;
mod cancellation;
mod constants;
mod delivery_ledger;
mod delivery_outcome;
mod delivery_queue;
mod dispatch_hold;
mod environment;
mod event_replay;
mod execution_identity;
mod executions;
mod incidents;
mod job_definition;
mod jobs;
mod jobs_invariants;
mod jobs_model_pin;
mod jobs_time;
mod memory_status;
mod methods_prompt;
mod missed_runs;
mod network;
mod occurrences;
mod package;
mod platforms_a2a_adapter;
mod platforms_a2a_card_signature;
mod platforms_a2a_protocol;
mod platforms_a2a_security;
mod platforms_a2a_tools;
mod platforms_base;
mod platforms_buzz_adapter;
mod platforms_discord_adapter;
mod platforms_email_adapter;
mod platforms_helpers;
mod platforms_photon_sidecar_paths;
mod platforms_signal_adapter;
mod platforms_signal_signal_format;
mod platforms_signal_signal_rate_limit;
mod platforms_sms_adapter;
mod platforms_teams_adapter;
mod platforms_telegram_adapter;
mod platforms_telegram_callback_answer;
mod platforms_telegram_inline_picker;
mod platforms_telegram_rich_parts;
mod platforms_telegram_standalone;
mod platforms_telegram_telegram_album;
mod platforms_telegram_telegram_audio_meta;
mod platforms_telegram_telegram_batching;
mod platforms_telegram_telegram_chunking;
mod platforms_telegram_telegram_context;
mod platforms_telegram_telegram_dm_topic_send;
mod platforms_telegram_telegram_draft_budget;
mod platforms_telegram_telegram_entities;
mod platforms_telegram_telegram_flood_cooldown;
mod platforms_telegram_telegram_flood_window;
mod platforms_telegram_telegram_held_inbound;
mod platforms_telegram_telegram_ids;
mod platforms_telegram_telegram_ingress;
mod platforms_telegram_telegram_latex;
mod platforms_telegram_telegram_live_gates;
mod platforms_telegram_telegram_live_location;
mod platforms_telegram_telegram_markdown;
mod platforms_telegram_telegram_media_flood;
mod platforms_telegram_telegram_media_group;
mod platforms_telegram_telegram_network;
mod platforms_telegram_telegram_polling_probe;
mod platforms_telegram_telegram_pool;
mod platforms_telegram_telegram_resolved_prompt;
mod platforms_telegram_telegram_send_errors;
mod platforms_telegram_telegram_send_path_recovery;
mod platforms_telegram_telegram_split;
mod platforms_telegram_telegram_status;
mod platforms_telegram_telegram_status_indicator;
mod platforms_telegram_telegram_text_photo_pairing;
mod platforms_telegram_telegram_topic_routing;
mod platforms_telegram_telegram_topic_transfer;
mod platforms_telegram_telegram_typing_gate;
mod platforms_telegram_telegram_vault_code;
mod platforms_telegram_update_admission;
mod platforms_whatsapp_adapter;
mod platforms_whatsapp_bridge_ownership;
mod platforms_whatsapp_cloud_adapter;
mod platforms_whatsapp_common;
mod plugins_state;
mod prompt_attachments;
mod quota_hold;
mod relay_redial_backoff;
mod run_busy;
mod run_notifications_ownership;
mod run_startup;
mod scheduler;
mod scheduler_authority;
mod scheduler_bookkeeping;
mod scheduler_gateway_gate;
mod scheduler_ownership;
mod scheduler_preflight;
mod scheduler_provider;
mod scheduler_tick;
mod scheduler_turn_verdict;
mod scheduler_worktree_maintenance;
mod server;
mod session;
mod session_ancillary;
mod session_authority;
mod session_busy_controls;
mod session_clarify_lock;
mod session_cli_turn;
mod session_cold_review;
mod session_completion_notes;
mod session_connections;
mod session_db_recovery;
mod session_envelope;
mod session_events;
mod session_execution;
mod session_finite;
mod session_hello;
mod session_identity;
mod session_inbox;
mod session_ingress;
mod session_ingress_burst;
mod session_ingress_context;
mod session_ingress_live_turn;
mod session_ingress_media;
mod session_lifecycle;
mod session_moa_turn;
mod session_operator;
mod session_pending_controls;
mod session_persistence;
mod session_policy;
mod session_policy_credentials;
mod session_policy_refresh;
mod session_presence;
mod session_producer_lifecycle;
mod session_prompt_hooks;
mod session_queue_batch;
mod session_queue_hold;
mod session_queued_controls;
mod session_readiness;
mod session_recovery;
mod session_results;
mod session_retirement;
mod session_retry_admission;
mod session_routing_state;
mod session_server_requests;
mod session_settlement_recovery;
mod session_tool_events;
mod session_unattended_unknown;
mod session_vault_code_card;
mod session_vault_prompt;
mod session_viewer_automation;
mod session_viewer_close;
mod status;
mod store;
mod store_health;
mod stream_consumer_fallback;
mod stream_consumer_transport;
mod transport;
mod turn_lease;
mod unreachable_retry;
mod ws;
mod ws_legacy_fallback;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    authz_mixin::NAMES,
    bot_chat_legacy::NAMES,
    cancellation::NAMES,
    constants::NAMES,
    delivery_ledger::NAMES,
    delivery_outcome::NAMES,
    delivery_queue::NAMES,
    dispatch_hold::NAMES,
    environment::NAMES,
    event_replay::NAMES,
    execution_identity::NAMES,
    executions::NAMES,
    incidents::NAMES,
    job_definition::NAMES,
    jobs::NAMES,
    jobs_invariants::NAMES,
    jobs_model_pin::NAMES,
    jobs_time::NAMES,
    memory_status::NAMES,
    methods_prompt::NAMES,
    missed_runs::NAMES,
    network::NAMES,
    occurrences::NAMES,
    package::NAMES,
    platforms_a2a_adapter::NAMES,
    platforms_a2a_card_signature::NAMES,
    platforms_a2a_protocol::NAMES,
    platforms_a2a_security::NAMES,
    platforms_a2a_tools::NAMES,
    platforms_base::NAMES,
    platforms_buzz_adapter::NAMES,
    platforms_discord_adapter::NAMES,
    platforms_email_adapter::NAMES,
    platforms_helpers::NAMES,
    platforms_photon_sidecar_paths::NAMES,
    platforms_signal_adapter::NAMES,
    platforms_signal_signal_format::NAMES,
    platforms_signal_signal_rate_limit::NAMES,
    platforms_sms_adapter::NAMES,
    platforms_teams_adapter::NAMES,
    platforms_telegram_adapter::NAMES,
    platforms_telegram_callback_answer::NAMES,
    platforms_telegram_inline_picker::NAMES,
    platforms_telegram_rich_parts::NAMES,
    platforms_telegram_standalone::NAMES,
    platforms_telegram_telegram_album::NAMES,
    platforms_telegram_telegram_audio_meta::NAMES,
    platforms_telegram_telegram_batching::NAMES,
    platforms_telegram_telegram_chunking::NAMES,
    platforms_telegram_telegram_context::NAMES,
    platforms_telegram_telegram_dm_topic_send::NAMES,
    platforms_telegram_telegram_draft_budget::NAMES,
    platforms_telegram_telegram_entities::NAMES,
    platforms_telegram_telegram_flood_cooldown::NAMES,
    platforms_telegram_telegram_flood_window::NAMES,
    platforms_telegram_telegram_held_inbound::NAMES,
    platforms_telegram_telegram_ids::NAMES,
    platforms_telegram_telegram_ingress::NAMES,
    platforms_telegram_telegram_latex::NAMES,
    platforms_telegram_telegram_live_gates::NAMES,
    platforms_telegram_telegram_live_location::NAMES,
    platforms_telegram_telegram_markdown::NAMES,
    platforms_telegram_telegram_media_flood::NAMES,
    platforms_telegram_telegram_media_group::NAMES,
    platforms_telegram_telegram_network::NAMES,
    platforms_telegram_telegram_polling_probe::NAMES,
    platforms_telegram_telegram_pool::NAMES,
    platforms_telegram_telegram_resolved_prompt::NAMES,
    platforms_telegram_telegram_send_errors::NAMES,
    platforms_telegram_telegram_send_path_recovery::NAMES,
    platforms_telegram_telegram_split::NAMES,
    platforms_telegram_telegram_status::NAMES,
    platforms_telegram_telegram_status_indicator::NAMES,
    platforms_telegram_telegram_text_photo_pairing::NAMES,
    platforms_telegram_telegram_topic_routing::NAMES,
    platforms_telegram_telegram_topic_transfer::NAMES,
    platforms_telegram_telegram_typing_gate::NAMES,
    platforms_telegram_telegram_vault_code::NAMES,
    platforms_telegram_update_admission::NAMES,
    platforms_whatsapp_adapter::NAMES,
    platforms_whatsapp_bridge_ownership::NAMES,
    platforms_whatsapp_cloud_adapter::NAMES,
    platforms_whatsapp_common::NAMES,
    plugins_state::NAMES,
    prompt_attachments::NAMES,
    quota_hold::NAMES,
    relay_redial_backoff::NAMES,
    run_busy::NAMES,
    run_notifications_ownership::NAMES,
    run_startup::NAMES,
    scheduler::NAMES,
    scheduler_authority::NAMES,
    scheduler_bookkeeping::NAMES,
    scheduler_gateway_gate::NAMES,
    scheduler_ownership::NAMES,
    scheduler_preflight::NAMES,
    scheduler_provider::NAMES,
    scheduler_tick::NAMES,
    scheduler_turn_verdict::NAMES,
    scheduler_worktree_maintenance::NAMES,
    server::NAMES,
    session::NAMES,
    session_ancillary::NAMES,
    session_authority::NAMES,
    session_busy_controls::NAMES,
    session_clarify_lock::NAMES,
    session_cli_turn::NAMES,
    session_cold_review::NAMES,
    session_completion_notes::NAMES,
    session_connections::NAMES,
    session_db_recovery::NAMES,
    session_envelope::NAMES,
    session_events::NAMES,
    session_execution::NAMES,
    session_finite::NAMES,
    session_hello::NAMES,
    session_identity::NAMES,
    session_inbox::NAMES,
    session_ingress::NAMES,
    session_ingress_burst::NAMES,
    session_ingress_context::NAMES,
    session_ingress_live_turn::NAMES,
    session_ingress_media::NAMES,
    session_lifecycle::NAMES,
    session_moa_turn::NAMES,
    session_operator::NAMES,
    session_pending_controls::NAMES,
    session_persistence::NAMES,
    session_policy::NAMES,
    session_policy_credentials::NAMES,
    session_policy_refresh::NAMES,
    session_presence::NAMES,
    session_producer_lifecycle::NAMES,
    session_prompt_hooks::NAMES,
    session_queue_batch::NAMES,
    session_queue_hold::NAMES,
    session_queued_controls::NAMES,
    session_readiness::NAMES,
    session_recovery::NAMES,
    session_results::NAMES,
    session_retirement::NAMES,
    session_retry_admission::NAMES,
    session_routing_state::NAMES,
    session_server_requests::NAMES,
    session_settlement_recovery::NAMES,
    session_tool_events::NAMES,
    session_unattended_unknown::NAMES,
    session_vault_code_card::NAMES,
    session_vault_prompt::NAMES,
    session_viewer_automation::NAMES,
    session_viewer_close::NAMES,
    status::NAMES,
    store::NAMES,
    store_health::NAMES,
    stream_consumer_fallback::NAMES,
    stream_consumer_transport::NAMES,
    transport::NAMES,
    turn_lease::NAMES,
    unreachable_retry::NAMES,
    ws::NAMES,
    ws_legacy_fallback::NAMES,
];
