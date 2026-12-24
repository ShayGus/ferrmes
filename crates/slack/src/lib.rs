//! The connection to Slack.
//!
//! Hermes uses two Python libraries for it, `slack_sdk` 3.51.0 and `slack_bolt` 1.31.1. This package does what the
//! Slack app of Hermes needs of them, in the same way:
//!
//! - [`client`]: the calls to the web address of Slack (`chat.postMessage` and others), and files.
//! - [`socket`]: the live connection ("Socket Mode") that brings the messages of people to the bot.
//! - [`objects`]: the classes of both libraries, for the store of the gateway.
//! - [`app`]: which function of the bot gets a message, a command or a click, and the answer that Slack waits for.
//!
//! `slack-morphism` 2.35.0 cannot do this work. Its live connection takes no proxy, drops each field of a message that it
//! does not know (Hermes needs `user_team` to see a person of another company), and writes the secret address into the
//! log. Its web client gives no headers, and Hermes reads `x-oauth-scopes` and `Retry-After`.
//!
//! This package knows nothing of the gateway. Texts of errors are those of the Python libraries, because the bot and the log
//! show them.

pub mod app;
mod body;
pub mod client;
mod error;
mod json;
mod methods;
mod net;
pub mod objects;
pub mod socket;
#[cfg(test)]
mod tests;
mod upload;

pub use error::{Error, Kind};
pub use upload::{File, Place, Source};
