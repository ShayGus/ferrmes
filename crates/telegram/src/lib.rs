//! The Telegram interface: it sends messages and files, and gets new messages.
//!
//! The names, the time limits, the errors and their texts are those of `python-telegram-bot`, the library that Hermes uses.
//! [`live`] has the objects that the functions of Hermes work with. The rest knows nothing of Hermes.

mod answer;
pub mod bot;
pub mod client;
pub mod error;
pub mod form;
pub mod hook;
mod html;
mod listen;
pub mod live;
pub mod methods;
mod net;
pub mod poll;
pub mod things;
pub mod ways;
pub mod wire;

/// The name of the usual server.
const HOST: &str = "api.telegram.org";
