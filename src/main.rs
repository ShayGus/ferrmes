use std::{
    os::unix::process::ExitStatusExt,
    process::{ExitCode, ExitStatus},
};

use clap::Parser;
use ferrmes::{Cli, with_causes};
use signal_hook::low_level::emulate_default_handler;

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(answer) = cli.swap() {
        return match answer {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("ferrmes: {}", with_causes(&error));
                ExitCode::FAILURE
            }
        };
    }
    if let Err(error) = cli.take_the_name_of_a_gateway() {
        eprintln!("ferrmes: Hermes does not see this gateway in the list of processes: {error}");
    }
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("ferrmes: cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let end = runtime.block_on(cli.run());
    // A disk that hangs in the last write must not hold the end of the program.
    runtime.shutdown_background();
    match end {
        Ok(end) => end_like(end),
        Err(error) => {
            eprintln!("ferrmes: {}", with_causes(&error));
            ExitCode::FAILURE
        }
    }
}

/// Ends with the same exit code, or with the same signal.
fn end_like(end: ExitStatus) -> ExitCode {
    if let Some(signal) = end.signal()
        && let Err(error) = emulate_default_handler(signal)
    {
        eprintln!("ferrmes: cannot end with the signal {signal}: {error}");
    }
    end.code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from)
}
