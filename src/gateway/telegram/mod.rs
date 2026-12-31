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
mod live;
mod message;
mod model;
mod mute;
mod origin;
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

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
fn strip(text: &str) -> &str {
    text.trim_matches(|sign: char| sign.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&sign))
}

#[cfg(test)]
mod tests;
