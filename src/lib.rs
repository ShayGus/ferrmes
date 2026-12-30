//! Rust port of Hermes Agent. Today it has the first part of the gateway.
//!
//! The gateway is the background program that the `hermes` command talks to. This part finds or
//! makes the profile home, lets the command connect, opens a chat, sends each message to the model
//! and returns the answer. README.md lists what is not ported.

pub mod brand;
mod cli;
mod gateway;
mod logging;
pub mod startup_watchdog;

use std::error::Error;

pub use cli::{Cli, Ended};
pub use gateway::{GatewayError, end_gateway, media_extract, stream_consumer};

/// The text of an error and of all errors that caused it.
#[must_use]
pub fn with_causes(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text = format!("{text}: {error}");
        cause = error.source();
    }
    text
}
