//! The chat apps in the gateway: when one starts, who may use it, which chat a message belongs to and what comes back.
//!
//! [`app::App`] is what one chat app says about itself, and its `Channel` in `ferrmes_channels` is how it sends. All else
//! is the same for each of them. What only one of them does is in [`telegram`] and in [`whatsapp`].

mod access;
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
mod wording;

pub(super) use bots::Bots;
pub(crate) use pairing::{PairingError, PairingStore};
pub(super) use resume::{
    clean_shutdown_marker_path, clear_pre_drain_resume_pending,
    mark_active_sessions_resume_pending, record_shutdown_stuck_strikes, startup_recovery,
};

use super::text::strip;

/// The names of the commands that no plugin can have.
pub(super) fn taken_commands() -> Vec<String> {
    registry::taken().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests;
