//! The bridge to WhatsApp. It is a program in Node.js that the gateway starts. It answers HTTP requests on a port of
//! this computer, and it holds the connection to WhatsApp.

pub(in crate::gateway::apps) mod ports;
pub(in crate::gateway::apps) mod process;
pub(in crate::gateway::apps) mod start;
pub(in crate::gateway::apps) mod state;
pub(in crate::gateway::apps) mod token;

pub(super) use token::{FILE as TOKEN_FILE, headers};
