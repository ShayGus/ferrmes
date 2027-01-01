//! Telegram in the gateway: when it starts, who may use it and which chat a message belongs to.

mod access;
mod approvals;
mod bot_loops;
mod cards;
mod chats;
mod commands;
mod config;
mod confirm;
mod delivery;
mod desk;
mod display;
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
mod resume;
mod rooms;
mod runner;
mod saving;
mod sent_files;
mod session_context;
mod session_key;
mod strangers;
mod talk;
mod topics;
mod turn;
mod typing;
mod variables;
mod voices;
mod waiting;
mod wording;

pub(crate) use pairing::{PairingError, PairingStore};
pub(super) use resume::{
    clean_shutdown_marker_path, clear_pre_drain_resume_pending,
    mark_active_sessions_resume_pending, record_shutdown_stuck_strikes, startup_recovery,
};
pub(super) use runner::Bot;

use super::text::strip;

/// The names of the commands that no plugin can have.
pub(super) fn taken_commands() -> Vec<String> {
    registry::taken().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests;
