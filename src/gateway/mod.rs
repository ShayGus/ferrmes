//! The gateway: the background program that the `hermes` command and the chat apps talk to.
//!
//! The gateway of Hermes has 13,900 functions, and Rust takes them over one after the other. ferrmes is the process of
//! the gateway. Behind it, the Python program of the installed Hermes runs the whole original gateway ([`program`]),
//! and asks Rust for each function that Rust has ([`rules`]). PORTING.md says what is Rust and what is still Python.

#[cfg(test)]
mod bridge;
mod live;
mod pieces;
mod program;
mod swap;

use ferrmes_base::{files, rules};
#[cfg(test)]
use ferrmes_delivery::delivery;
use std::{env, ffi::OsString, process::ExitStatus};
use tokio::runtime::Runtime;

pub(crate) use rules::log::{is_in_a_call, layer as lines_for_hermes};

/// The gateway could not start, or nobody knows how it ended.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct GatewayError(#[from] GatewayProblem);

#[derive(Debug, thiserror::Error)]
enum GatewayProblem {
    #[error(transparent)]
    Program(#[from] program::ProgramError),
    #[error(transparent)]
    Agent(#[from] ferrmes_agent::ProgramError),
    #[error(transparent)]
    Launch(#[from] ferrmes_agent::launch::LaunchError),
    #[error("cannot start the gateway of Hermes")]
    OwnGateway(#[source] std::io::Error),
    #[error("the event loop of the gateway broke: {0}")]
    Loop(ferrmes_objects::Error),
}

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

/// With this variable, the gateway runs without the Python gateway: Rust has its objects, and Python only the agent.
const LIVE: &str = "FERRMES_LIVE";

/// Runs the gateway until it ends. `arguments` are those of the `hermes` command.
///
/// It is not `async`, because a program that waits for a future of this library gets all the code of that future
/// a second time, and the release build then needs more than 16 GB of memory.
pub(crate) fn run(runtime: &Runtime, arguments: Vec<OsString>) -> Result<ExitStatus, GatewayError> {
    let end = if env::var_os(LIVE).is_some() {
        live::run(runtime, arguments)
    } else {
        runtime
            .block_on(program::run(arguments))
            .map_err(GatewayProblem::from)
    };
    Ok(end?)
}
