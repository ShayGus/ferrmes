//! The command line. It uses the names of the `hermes` commands and options.

mod argparse;
mod doctor;
mod pairing;
mod plugins;
mod prompt_size;
mod sessions;
mod terminal;
mod webhook;
mod whatsapp;

use std::process::ExitCode;

use clap::{ArgAction, Args, Parser, Subcommand};
use tracing::level_filters::LevelFilter;

use crate::{
    gateway::{self, GatewayError, HomeSources, Manner},
    logging,
};

// The root parser diagnostic in Hermes v1.0.8. See test-kit/HERMES-LICENSE.
const USAGE: &str = "usage: ferrmes [-h] [--version] [-z PROMPT] [--usage-file PATH]
              [--cpu-profile PATH] [-m MODEL] [--provider PROVIDER]
              [--reasoning LEVEL] [-t TOOLSETS] [--resume SESSION]
              [--no-restore-cwd] [--in DIR] [--continue [SESSION_NAME]]
              [--worktree] [--accept-hooks] [--skills SKILLS] [--yolo]
              [--pass-session-id] [--checkpoints] [--ignore-user-config]
              [--ignore-rules] [--safe-mode] [--tui] [--native] [--cli]
              [--dev]
              <command> ...";

/// Autonomous AI agent gateway and CLI.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// The ferrmes profile.
    #[arg(short, long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// The background gateway process.
    #[command(subcommand)]
    Gateway(Gateway),
    /// Set up `WhatsApp` integration
    #[command(name = "whatsapp", infer_long_args = true, override_help = whatsapp::HELP)]
    WhatsApp(whatsapp::Setup),
    /// Set up `WhatsApp` Business Cloud API integration
    #[command(name = "whatsapp-cloud", override_help = whatsapp::BUSINESS_HELP)]
    WhatsAppBusiness(whatsapp::BusinessSetup),
    /// Manage dynamic webhook subscriptions
    #[command(name = "webhook", disable_help_flag = true)]
    Webhook(webhook::Options),
    /// Check, repair and shrink the session store
    #[command(name = "sessions", disable_help_flag = true)]
    Sessions(sessions::Options),
    /// Check the session store
    #[command(name = "doctor", disable_help_flag = true)]
    Doctor(doctor::Options),
    /// Show a byte breakdown of the system prompt + tool schemas
    #[command(name = "prompt-size", disable_help_flag = true)]
    PromptSize(prompt_size::Options),
    /// Manage DM pairing codes for user authorization
    #[command(name = "pairing", disable_help_flag = true)]
    Pairing(pairing::Options),
    /// Install a plugin.
    #[command(disable_help_flag = true)]
    Plugins(plugins::Options),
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
    /// Write nothing of the log to stderr. The files of the log stay the same.
    #[arg(short, long)]
    quiet: bool,
    /// Write more of the log to stderr: -v also the usual events, -vv all.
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

/// How a command ended.
#[derive(Debug)]
pub enum Ended {
    Command(ExitCode),
    /// The process has to end with [`crate::end_gateway`].
    Gateway(u8),
}

struct ProcessGuard;

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        crate::startup_watchdog::disarm();
    }
}

impl Cli {
    /// Starts startup-only protection before building the runtime or reading the gateway config.
    #[must_use]
    pub fn prepare_process(parsed: Option<&Self>) -> impl Drop + use<> {
        let is_gateway = parsed.is_some_and(|cli| matches!(cli.command, Command::Gateway(_)));
        let sources = HomeSources::from_env(parsed.and_then(|cli| cli.profile.clone()));
        if let Some(home) = sources.early_path(is_gateway) {
            if is_gateway {
                crate::startup_watchdog::arm(home.clone(), gateway::RESTART_ME);
            }
            let root = gateway::root_of(&home);
            let reserve = ferrmes_storage::disk_space::Reserve::at(&root);
            if reserve.release_if_full() {
                eprintln!("Warning: {}", reserve.release_notice(&home));
            }
        }
        ProcessGuard
    }

    /// Runs the command. It returns the exit code when the command has ended.
    ///
    /// # Errors
    ///
    /// Returns a [`GatewayError`] when the gateway cannot start. The process has to end with [`crate::end_gateway`] then.
    pub async fn run(self) -> Result<Ended, GatewayError> {
        let home = HomeSources::from_env(self.profile);
        let result = match self.command {
            Command::Gateway(Gateway::Run(options)) => {
                return run_gateway(home, options).await.map(Ended::Gateway);
            }
            Command::Sessions(options) => Ok(options.run(home).await),
            Command::Doctor(options) => Ok(options.run(home).await),
            Command::Plugins(options) => Ok(options.run(home).await),
            Command::Pairing(options) => match home.setup_path().await {
                Ok(path) => options.run(path).await,
                Err(error) => Err(error),
            },
            Command::PromptSize(options) => match home.setup_path().await {
                Ok(path) => Ok(options.run(path).await),
                Err(error) => Err(error),
            },
            Command::WhatsApp(options) => match home.setup_path().await {
                Ok(path) => Ok(options.run(path).await),
                Err(error) => Err(error),
            },
            Command::WhatsAppBusiness(options) => match home.setup_path().await {
                Ok(path) => Ok(options.run(path).await),
                Err(error) => Err(error),
            },
            Command::Webhook(options) => match home.setup_path().await {
                Ok(path) => Ok(options.run(path).await),
                Err(error) => Err(error),
            },
        };
        logging::close();
        Ok(Ended::Command(result.unwrap_or_else(|error| {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        })))
    }
}

async fn run_gateway(home: HomeSources, options: Run) -> Result<u8, GatewayError> {
    let level_of_stderr = match (options.quiet, options.verbose) {
        (true, _) => LevelFilter::OFF,
        (false, 0) => LevelFilter::WARN,
        (false, 1) => LevelFilter::INFO,
        (false, _) => LevelFilter::DEBUG,
    };
    gateway::run(
        home,
        level_of_stderr,
        options.idle_exit,
        Manner {
            is_only_for_chats: options.sessions_only,
            replaces: options.replace,
            is_forced: options.force,
        },
    )
    .await
}
