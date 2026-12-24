//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.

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
mod inbox;
mod incidents;
mod job_args;
mod jobs;
mod jobs_normalize;
mod jobs_oneshot_diagnostics;
mod jobs_time;
mod jobs_tristate;
mod lifecycle_guard;
mod monitor;
mod notepad;
mod occurrences;
mod plugin_api;
mod prompt_scan;
mod scheduler;
mod scheduler_adoption;
mod scheduler_delivery;
mod scheduler_delivery_media;
mod scheduler_delivery_origin;
mod scheduler_delivery_room;
mod scheduler_delivery_standalone;
mod scheduler_delivery_unloaded;
mod scheduler_preflight;
mod scheduler_provider;
mod scheduler_script;
mod script_reader;
mod store_health;
mod suggestion_catalog;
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
    inbox::NAMES,
    incidents::NAMES,
    job_args::NAMES,
    jobs::NAMES,
    jobs_normalize::NAMES,
    jobs_oneshot_diagnostics::NAMES,
    jobs_time::NAMES,
    jobs_tristate::NAMES,
    lifecycle_guard::NAMES,
    monitor::NAMES,
    notepad::NAMES,
    occurrences::NAMES,
    plugin_api::NAMES,
    prompt_scan::NAMES,
    scheduler::NAMES,
    scheduler_adoption::NAMES,
    scheduler_delivery::NAMES,
    scheduler_delivery_media::NAMES,
    scheduler_delivery_origin::NAMES,
    scheduler_delivery_room::NAMES,
    scheduler_delivery_standalone::NAMES,
    scheduler_delivery_unloaded::NAMES,
    scheduler_preflight::NAMES,
    scheduler_provider::NAMES,
    scheduler_script::NAMES,
    script_reader::NAMES,
    store_health::NAMES,
    suggestion_catalog::NAMES,
    suggestions::NAMES,
    worker_bootstrap::NAMES,
];
