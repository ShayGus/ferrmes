use std::process::ExitCode;

use clap::Parser;
use ferrmes::{Cli, Ended, end_gateway, with_causes};
use tokio::runtime::Runtime;

fn main() -> ExitCode {
    let parsed = Cli::try_parse();
    let _startup = Cli::prepare_process(parsed.as_ref().ok());
    let mut args = std::env::args_os().skip(1);
    if let (Some(flag), Some(raw), Some(command)) = (args.next(), args.next(), args.next())
        && (flag == "-p" || flag == "--profile")
        && [
            "webhook",
            "whatsapp",
            "whatsapp-cloud",
            "sessions",
            "doctor",
            "plugins",
            "prompt-size",
        ]
        .iter()
        .any(|known| command == *known)
        && let Some(raw) = raw.to_str()
        && !raw.starts_with('-')
        && !raw.contains(':')
        && let Err(error) = ferrmes_channels::normalize_profile(raw)
    {
        eprintln!("Error: {error}\nRun \x60hermes profile list\x60 to see your profiles.");
        return ExitCode::from(2);
    }
    let cli = parsed.unwrap_or_else(|error| error.exit());
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("ferrmes: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ended = runtime.block_on(cli.run());
    // A thread that waits for a disk must not hold up the end.
    runtime.shutdown_background();
    match ended {
        Ok(Ended::Command(code)) => code,
        Ok(Ended::Gateway(code)) => end_gateway(code),
        Err(error) => {
            if let Some(notice) = error.command_disk_notice() {
                eprintln!("Error: {notice}");
            } else {
                eprintln!("ferrmes: {}", with_causes(&error));
            }
            end_gateway(1)
        }
    }
}
