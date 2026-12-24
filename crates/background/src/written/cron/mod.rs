//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: --asked cron.blueprint_catalog cron.blueprint_plugins cron.bot_chat_legacy cron.cancellation cron.dispatch_hold cron.extra_fire cron.fire_claim_loss cron.incidents cron.jobs cron.jobs_normalize cron.jobs_oneshot_diagnostics cron.jobs_tristate cron.lifecycle_guard cron.notepad cron.plugin_api cron.scheduler cron.scheduler_adoption cron.scheduler_delivery cron.scheduler_delivery_media cron.scheduler_delivery_room cron.scheduler_delivery_standalone cron.scheduler_preflight cron.scheduler_provider cron.script_reader cron.store_health cron.suggestions cron.worker_bootstrap

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod blueprint_catalog;
mod blueprint_plugins;
mod bot_chat_legacy;
mod cancellation;
mod dispatch_hold;
mod extra_fire;
mod fire_claim_loss;
mod incidents;
mod jobs;
mod jobs_normalize;
mod jobs_oneshot_diagnostics;
mod jobs_tristate;
mod lifecycle_guard;
mod notepad;
mod plugin_api;
mod scheduler;
mod scheduler_adoption;
mod scheduler_delivery;
mod scheduler_delivery_media;
mod scheduler_delivery_room;
mod scheduler_delivery_standalone;
mod scheduler_preflight;
mod scheduler_provider;
mod script_reader;
mod store_health;
mod suggestions;
mod worker_bootstrap;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    blueprint_catalog::NAMES,
    blueprint_plugins::NAMES,
    bot_chat_legacy::NAMES,
    cancellation::NAMES,
    dispatch_hold::NAMES,
    extra_fire::NAMES,
    fire_claim_loss::NAMES,
    incidents::NAMES,
    jobs::NAMES,
    jobs_normalize::NAMES,
    jobs_oneshot_diagnostics::NAMES,
    jobs_tristate::NAMES,
    lifecycle_guard::NAMES,
    notepad::NAMES,
    plugin_api::NAMES,
    scheduler::NAMES,
    scheduler_adoption::NAMES,
    scheduler_delivery::NAMES,
    scheduler_delivery_media::NAMES,
    scheduler_delivery_room::NAMES,
    scheduler_delivery_standalone::NAMES,
    scheduler_preflight::NAMES,
    scheduler_provider::NAMES,
    script_reader::NAMES,
    store_health::NAMES,
    suggestions::NAMES,
    worker_bootstrap::NAMES,
];
