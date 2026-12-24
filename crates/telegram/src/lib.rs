//! The Telegram interface: it sends messages and files, and gets new messages.
//!
//! It knows nothing of Hermes. The names, the time limits, the errors and their texts are those of `python-telegram-bot`,
//! the library that Hermes uses.

mod answer;
pub mod bot;
pub mod client;
pub mod error;
pub mod form;
pub mod hook;
pub mod methods;
pub mod poll;
pub mod things;
pub mod ways;
pub mod wire;

/// The name of the usual server.
const HOST: &str = "api.telegram.org";
