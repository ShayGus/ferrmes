//! Telegram in the gateway: when it starts, who may use it and which chat a message belongs to.

mod access;
mod bot_loops;
mod config;
mod live;
mod pairing;
mod port;
mod runner;
mod session_context;
mod session_key;
mod strangers;
mod variables;

pub(crate) use pairing::{PairingError, PairingStore};
pub(super) use runner::Bot;

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
fn strip(text: &str) -> &str {
    text.trim_matches(|sign: char| sign.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&sign))
}

#[cfg(test)]
mod tests;
