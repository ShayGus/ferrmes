//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

#![allow(
    unused_assignments,
    unused_parens,
    reason = "a script writes these files, line by line from Python"
)]

mod account_usage;
mod account_usage_nous;
mod agent_plugins;
mod audio_container;
mod automation;
mod auxiliary_task_config;
mod banner;
mod billing_links;
mod billing_usage;
mod billing_view;
mod commands;
mod commands_completion;
mod commands_platforms;
mod compaction_display;
mod completion_notices_awaiting;
mod completion_notices_rendering;
mod debug;
mod debug_redaction;
mod debug_summary;
mod delivery_status;
mod desktop_lease;
mod desktop_runtime;
mod display;
mod dm_delivery;
mod failure_reasons;
mod focus_view;
mod goal_command;
mod goals;
mod goals_manager;
mod heartbeat;
mod hermes_cli;
mod history_commentary;
mod hosted_rooms;
mod i18n_layers;
mod imports;
mod init_command;
mod insights;
mod inventory;
mod legacy_local;
mod live_delivery;
mod local_create;
mod loops;
mod manual_compression_feedback;
mod markdown_tables;
mod media;
mod media_input;
mod message_metadata;
mod notification_presentation;
mod onboarding;
mod onboarding_record;
mod onboarding_run;
mod onboarding_session;
mod partial_compress;
mod persisted_turn_receipt;
mod personality;
mod plan_limits;
mod plan_prompt;
mod provider_media;
mod relay;
mod reply_quote;
mod results;
mod roster_probe;
mod session_activity;
mod session_client_env;
mod session_export;
mod session_export_md;
mod session_listing;
mod session_rescue;
mod session_reset_retirement;
mod session_retention;
mod session_source;
mod shell_hooks;
mod skill_bundles;
mod skill_commands;
mod skill_utils;
mod skin_engine;
mod slash_confirm;
mod slash_exec;
mod staged_uploads;
mod state_compat;
mod stream_diag;
mod subscription_view;
mod synthesis_text_normalize;
mod terminal_image;
mod tips;
mod turn_author;
mod turn_explainers;
mod turn_facade_lease;
mod turn_failure_copy;
mod turns;
mod voice_mode_transcript;
mod voice_wake_gate;
mod wake_word_phrases;
mod working_diff;
mod write_approval_commands;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    account_usage::NAMES,
    account_usage_nous::NAMES,
    agent_plugins::NAMES,
    audio_container::NAMES,
    automation::NAMES,
    auxiliary_task_config::NAMES,
    banner::NAMES,
    billing_links::NAMES,
    billing_usage::NAMES,
    billing_view::NAMES,
    commands::NAMES,
    commands_completion::NAMES,
    commands_platforms::NAMES,
    compaction_display::NAMES,
    completion_notices_awaiting::NAMES,
    completion_notices_rendering::NAMES,
    debug::NAMES,
    debug_redaction::NAMES,
    debug_summary::NAMES,
    delivery_status::NAMES,
    desktop_lease::NAMES,
    desktop_runtime::NAMES,
    display::NAMES,
    dm_delivery::NAMES,
    failure_reasons::NAMES,
    focus_view::NAMES,
    goal_command::NAMES,
    goals::NAMES,
    goals_manager::NAMES,
    heartbeat::NAMES,
    hermes_cli::NAMES,
    history_commentary::NAMES,
    hosted_rooms::NAMES,
    i18n_layers::NAMES,
    imports::NAMES,
    init_command::NAMES,
    insights::NAMES,
    inventory::NAMES,
    legacy_local::NAMES,
    live_delivery::NAMES,
    local_create::NAMES,
    loops::NAMES,
    manual_compression_feedback::NAMES,
    markdown_tables::NAMES,
    media::NAMES,
    media_input::NAMES,
    message_metadata::NAMES,
    notification_presentation::NAMES,
    onboarding::NAMES,
    onboarding_record::NAMES,
    onboarding_run::NAMES,
    onboarding_session::NAMES,
    partial_compress::NAMES,
    persisted_turn_receipt::NAMES,
    personality::NAMES,
    plan_limits::NAMES,
    plan_prompt::NAMES,
    provider_media::NAMES,
    relay::NAMES,
    reply_quote::NAMES,
    results::NAMES,
    roster_probe::NAMES,
    session_activity::NAMES,
    session_client_env::NAMES,
    session_export::NAMES,
    session_export_md::NAMES,
    session_listing::NAMES,
    session_rescue::NAMES,
    session_reset_retirement::NAMES,
    session_retention::NAMES,
    session_source::NAMES,
    shell_hooks::NAMES,
    skill_bundles::NAMES,
    skill_commands::NAMES,
    skill_utils::NAMES,
    skin_engine::NAMES,
    slash_confirm::NAMES,
    slash_exec::NAMES,
    staged_uploads::NAMES,
    state_compat::NAMES,
    stream_diag::NAMES,
    subscription_view::NAMES,
    synthesis_text_normalize::NAMES,
    terminal_image::NAMES,
    tips::NAMES,
    turn_author::NAMES,
    turn_explainers::NAMES,
    turn_facade_lease::NAMES,
    turn_failure_copy::NAMES,
    turns::NAMES,
    voice_mode_transcript::NAMES,
    voice_wake_gate::NAMES,
    wake_word_phrases::NAMES,
    working_diff::NAMES,
    write_approval_commands::NAMES,
];
