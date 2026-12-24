//! The connection to Google Chat: the requests of the bot, its messages from Pub/Sub, and the logins.

mod callers;
mod chat;
mod consent;
mod events;
mod login;
mod names;
mod tunnel;
mod web;

pub use names::NAMES;
