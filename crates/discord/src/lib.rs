//! A Discord client: web requests, the live connection, and what comes in on it. It does what Hermes
//! uses of `discord.py` 2.7.1, with the same limits, repeats and error texts. It knows nothing of the
//! gateway and of Python.
//!
//! Parts of it follow the code of `discord.py`, Copyright (c) 2015-present Rapptz, MIT license.

mod bridge;
pub mod client;
pub mod commands;
pub mod embed;
pub mod error;
pub mod gateway;
pub mod http;
pub mod interaction;
pub mod message;
pub mod model;
pub mod net;
pub mod objects;
pub mod send;
#[cfg(test)]
mod testing;
pub mod ui;
pub mod voice;

/// The start of the time of Discord: 1 January 2015, in milliseconds.
const EPOCH: i64 = 1_420_070_400_000;

/// When a thing with this id was made, in milliseconds since 1970.
pub fn snowflake_millis(id: u64) -> i64 {
    i64::try_from(id >> 22).unwrap_or(i64::MAX - EPOCH) + EPOCH
}

/// A time that Discord gives in seconds. A wrong one is no time.
fn seconds(value: f64) -> std::time::Duration {
    std::time::Duration::try_from_secs_f64(value).unwrap_or_default()
}
