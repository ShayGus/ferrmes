//! The gateway: the background program that the `hermes` command and the chat apps talk to.
//!
//! The gateway of Hermes has 13,900 functions, and Rust takes them over one after the other. ferrmes is the process of
//! the gateway. Behind it, the Python program of the installed Hermes runs the whole original gateway ([`program`]),
//! and asks Rust for each function that Rust has ([`rules`]). PORTING.md says what is Rust and what is still Python.

mod access;
mod address;
mod apps;
mod automation;
#[cfg(test)]
mod bridge;
mod busy;
mod clients;
mod commands;
mod delivery;
mod files;
mod life;
mod pattern;
mod profiles;
mod program;
mod python;
mod relay;
mod rules;
mod swap;
mod text;
mod time;
mod turn;
mod web;

use std::{ffi::OsString, process::ExitStatus};

pub(crate) use rules::log::{is_in_a_call, layer as lines_for_hermes};

/// The gateway could not start, or nobody knows how it ended.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct GatewayError(#[from] program::ProgramError);

/// The gateway of the installed Hermes could not change.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct SwapError(#[from] swap::SwapError);

/// What to do with the gateway of the installed Hermes.
#[derive(Clone, Copy, Debug, clap::Subcommand)]
pub(crate) enum Swap {
    /// Let ferrmes run as the gateway of the installed Hermes.
    On,
    /// Let Hermes run its own gateway again.
    Off,
    /// Say which gateway the installed Hermes starts.
    Status,
}

/// Changes the gateway of the installed Hermes. Returns what to tell the person.
pub(crate) fn swap(action: Swap) -> Result<String, SwapError> {
    let swap = swap::Swap::find()?;
    Ok(match action {
        Swap::On => swap.on()?,
        Swap::Off => swap.off()?,
        Swap::Status => swap.status(),
    })
}

/// Runs the gateway until it ends. `arguments` are those of the `hermes` command.
pub(crate) async fn run(arguments: Vec<OsString>) -> Result<ExitStatus, GatewayError> {
    Ok(program::run(arguments).await?)
}
