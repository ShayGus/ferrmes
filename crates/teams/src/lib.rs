//! Microsoft Teams, in place of the packages `microsoft-teams-*` 2.3.0 for Python.
//!
//! [`bot::Bot`] sends to a chat, and [`callers::Callers`] checks who sends to the bot. [`NAMES`] gives both to the rules
//! of the chat app, under the names of the Python packages.

pub mod bot;
pub mod callers;
pub mod cloud;
pub mod login;
mod names;
pub mod web;

pub use names::NAMES;
