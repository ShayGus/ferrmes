//! How an answer gets to a chat app: its text, its files, its buttons and its voice.

pub mod delivery;

use ferrmes_base::{address, files, pattern, python, rules, time};

use ferrmes_commands::commands;
