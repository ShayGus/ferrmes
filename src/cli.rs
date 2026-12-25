//! The command line. It uses the names of the `hermes` commands and options.

use std::process::ExitCode;

use clap::{ArgAction, Args, Parser, Subcommand};
use tracing::level_filters::LevelFilter;

use crate::gateway::{self, GatewayError, HomeSources, Manner};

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
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is an option of the command line"
)]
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
    /// Serve chats only. This gateway has nothing else, but one without the option can take its place.
    #[arg(long, hide = true)]
    sessions_only: bool,
    /// Take the place of the gateway that runs.
    #[arg(long)]
    replace: bool,
    /// Start also when another gateway of this user serves the profile, or when a service runs.
    #[arg(long)]
    force: bool,
}

impl Cli {
    /// Runs the command. It returns the exit code when the command has ended.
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
        tracing_subscriber::fmt()
            .with_max_level(level)
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .init();
        gateway::run(
            HomeSources::from_env(self.profile),
            options.idle_exit,
            Manner {
                is_only_for_chats: options.sessions_only,
                replaces: options.replace,
                is_forced: options.force,
            },
        )
        .await
    }
}
