//! The command line. It is the one of the `hermes` command.

use std::{
    env,
    ffi::OsString,
    io,
    os::unix::process::CommandExt,
    path::Path,
    process::{self, ExitStatus},
};

use clap::{Args, Parser, Subcommand};
use tokio::runtime::Runtime;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::{
    Layer, filter::dynamic_filter_fn, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::gateway::{self, GatewayError, Swap, SwapError};

/// A Rust port of Hermes Agent. Only the gateway works today.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// The Hermes profile.
    #[arg(short, long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// The background program that the `hermes` command and the chat apps talk to.
    #[command(subcommand)]
    Gateway(Gateway),
    /// Changes the gateway of the installed Hermes to ferrmes, and back.
    #[command(subcommand)]
    Swap(Swap),
}

#[derive(Debug, Subcommand)]
enum Gateway {
    /// Run the gateway in this terminal until Ctrl-C.
    #[command(disable_help_flag = true)]
    Run(Run),
}

#[derive(Debug, Args)]
struct Run {
    /// The options of `hermes gateway run`, which checks them.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    options: Vec<OsString>,
}

impl Cli {
    /// Does the work of `swap`, and returns what to tell the person. The other commands need [`Cli::run`].
    #[must_use]
    pub fn swap(&self) -> Option<Result<String, SwapError>> {
        match self.command {
            Command::Swap(action) => Some(gateway::swap(action)),
            Command::Gateway(_) => None,
        }
    }

    /// Starts this program again under the name that Hermes expects, in the same process.
    ///
    /// Hermes finds out if a process is a gateway by its command line, for example in `hermes status`.
    ///
    /// # Errors
    ///
    /// Returns the reason why the program keeps its name. It does not return after a new start.
    pub fn take_the_name_of_a_gateway(&self) -> io::Result<()> {
        const NAME: &str = "hermes-gateway";
        let mut arguments = env::args_os();
        let name = arguments.next().unwrap_or_default();
        if Path::new(&name)
            .file_name()
            .is_some_and(|name| name == NAME)
        {
            return Ok(());
        }
        let program = env::current_exe()?;
        Err(process::Command::new(program)
            .arg0(NAME)
            .args(arguments)
            .exec())
    }

    /// Runs the gateway until it ends.
    ///
    /// It is not `async`, because a program that waits for a future of this library gets all the code of that future
    /// a second time, and the release build then needs more than 16 GB of memory.
    ///
    /// # Errors
    ///
    /// Returns a [`GatewayError`] when the gateway cannot start.
    pub fn run(self, runtime: &Runtime) -> Result<ExitStatus, GatewayError> {
        runtime.block_on(self.serve())
    }

    async fn serve(self) -> Result<ExitStatus, GatewayError> {
        let own_lines = tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_ansi(false)
            .with_filter(dynamic_filter_fn(|line, _| {
                *line.level() <= LevelFilter::WARN && !gateway::is_in_a_call()
            }));
        tracing_subscriber::registry()
            .with(own_lines)
            .with(gateway::lines_for_hermes())
            .init();
        gateway::run(env::args_os().skip(1).collect()).await
    }
}
