use std::process::ExitCode;

use clap::Parser;
use ferrmes::{Cli, with_causes};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("ferrmes: cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let exit_code = runtime.block_on(cli.run()).unwrap_or_else(|error| {
        eprintln!("ferrmes: {}", with_causes(&error));
        ExitCode::FAILURE
    });
    // A disk that hangs in the last write must not hold the end of the program.
    runtime.shutdown_background();
    exit_code
}
