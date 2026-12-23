//! The command line. It uses the names of the `hermes` commands and options.

use std::{
    env, io,
    os::unix::process::CommandExt,
    path::Path,
    process::{self, ExitCode},
};

use clap::{ArgAction, Args, Parser, Subcommand};
use tracing::level_filters::LevelFilter;
use tracing_subscriber::{
    Layer, filter::dynamic_filter_fn, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::gateway::{self, GatewayError, HomeSources};

/// A Rust port of Hermes Agent. Only a part of the gateway works today.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// The Hermes profile. Only `default` works today.
    #[arg(short, long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// The background program that the `hermes` command talks to.
    #[command(subcommand)]
    Gateway(Gateway),
}

#[derive(Debug, Subcommand)]
enum Gateway {
    /// Run the gateway in this terminal until Ctrl-C.
    Run(Run),
}

#[derive(Debug, Args)]
struct Run {
    /// Write only warnings and errors to the log on stderr.
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,
    /// Write more to the log on stderr.
    #[arg(short, long, action = ArgAction::Count)]
    verbose: u8,
    /// Stop when no chat used the gateway for `gateway.unmanaged_idle_exit_seconds`.
    #[arg(long, hide = true)]
    idle_exit: bool,
    /// Serve chats only. This gateway has nothing else, so the option changes nothing.
    #[arg(long, hide = true)]
    sessions_only: bool,
}

impl Cli {
    /// Starts this program again under the name that Hermes expects, in the same process.
    ///
    /// Hermes finds out if a process is a gateway by its command line, for example in `hermes status`.
    ///
    /// # Errors
    ///
    /// Returns the reason why the program keeps its name. It does not return after a new start.
    pub fn take_the_name_of_a_gateway(&self) -> io::Result<()> {
        const NAME: &str = "hermes-gateway";
        let Command::Gateway(Gateway::Run(_)) = self.command;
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

    /// Runs the command. It returns when the command has ended, with the code for the shell.
    ///
    /// # Errors
    ///
    /// Returns a [`GatewayError`] when the gateway cannot start.
    pub async fn run(self) -> Result<ExitCode, GatewayError> {
        let Command::Gateway(Gateway::Run(options)) = self.command;
        let level = match (options.quiet, options.verbose) {
            (true, _) => LevelFilter::WARN,
            (false, 0) => LevelFilter::INFO,
            (false, _) => LevelFilter::DEBUG,
        };
        let own_lines = tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .with_filter(dynamic_filter_fn(move |line, _| {
                *line.level() <= level && !gateway::is_in_a_call()
            }));
        tracing_subscriber::registry()
            .with(own_lines)
            .with(gateway::lines_for_hermes())
            .init();
        gateway::run(HomeSources::from_env(self.profile), options.idle_exit).await
    }
}
