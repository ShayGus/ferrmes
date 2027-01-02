//! The chat apps in the gateway: when one starts, who may use it, which chat a message belongs to and what comes back.
//!
//! [`app::App`] is what one chat app says about itself, and its `Channel` in `ferrmes_channels` is how it sends. All else
//! is the same for each of them. What only one of them does is in its own module, such as [`telegram`] and [`whatsapp`].

mod a2a;
mod access;
mod api_server;
mod app;
mod approvals;
mod bot_loops;
mod bots;
mod cards;
mod chats;
mod commands;
mod config;
mod confirm;
mod connection;
mod delivery;
mod desk;
mod display;
mod email;
mod lanes;
mod ledger;
mod listing;
mod live;
mod message;
mod model;
mod mute;
mod origin;
mod own_commands;
mod own_model;
mod pairing;
mod pause;
mod platform_changes;
mod port;
mod progress;
mod queue;
mod reasoning;
mod reconcile;
mod registry;
mod relay;
mod resume;
mod rooms;
mod runner;
mod saving;
mod sent_files;
mod session_context;
mod session_key;
mod sms;
mod strangers;
mod talk;
mod task_card;
mod telegram;
mod turn;
mod typing;
mod variables;
mod voices;
mod waiting;
mod webhook;
mod whatsapp;
mod whatsapp_business;
mod wording;

use super::plugins::live_settings;
use display::{Display, Switch};

pub(super) use bots::Bots;
pub(super) use chats::{entry_of_program, folder_of, open_of_program, origin_of};
pub(super) use listing::{Asks, servers_with_models};
pub(super) use live::LiveProfile;
pub(super) use own_model::has_own_model;
pub(crate) use pairing::{PairingError, PairingStore};
pub(super) use port::Port;
pub(super) use progress::emoji_for_programs;
pub(super) use queue::{native_inputs_store, release_unheld_media, select_fifo_head};
pub(super) use resume::{
    Interruption, clean_shutdown_marker_path, clear_pre_drain_resume_pending,
    clear_restart_failure_count, freshness_window, last_message_info,
    mark_active_sessions_resume_pending, record_shutdown_stuck_strikes,
    should_clear_resume_pending, startup_recovery, wrap_fresh_tool_tail,
};
pub(super) use talk::MOST_FOLLOWING;
pub(super) use turn::{AFTER_STOP, GaveUp};
pub(super) use wording::hide_failure;

use std::path::Path;

use super::text::strip;

/// Whether a program of the API server sees what the model says between its tools.
pub(super) fn shows_comments_to_programs(home: &Path) -> bool {
    let settings = live_settings().all(home).to_json();
    Display::new(settings, &api_server::ApiServer).is_on(Switch::ShowsComments)
}

/// The names of the commands that no plugin can have.
pub(super) fn taken_commands() -> Vec<String> {
    registry::taken().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests;
