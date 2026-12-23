//! The gateway: the background program that the `hermes` command and the chat apps talk to.
//!
//! The gateway of Hermes has 13,900 functions, and Rust takes them over one after the other. ferrmes is the process of
//! the gateway. Behind it, the Python program of the installed Hermes runs the whole original gateway ([`program`]),
//! and asks Rust for each function that Rust has ([`rules`]). PORTING.md says what is Rust and what is still Python.

mod access;
mod apps;
mod automation;
#[cfg(test)]
mod bridge;
mod busy;
mod commands;
mod delivery;
mod files;
mod life;
mod pattern;
mod profiles;
mod program;
mod python;
mod rules;
mod text;
mod time;

use std::{ffi::OsString, process::ExitStatus};

pub(crate) use rules::log::{is_in_a_call, layer as lines_for_hermes};

/// The gateway could not start, or nobody knows how it ended.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct GatewayError(#[from] program::ProgramError);

/// Runs the gateway until it ends. `arguments` are those of the `hermes` command.
pub(crate) async fn run(arguments: Vec<OsString>) -> Result<ExitStatus, GatewayError> {
    Ok(program::run(arguments).await?)
}
