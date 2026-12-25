use std::process::ExitCode;

use clap::Parser;
use ferrmes::{Cli, with_causes};
use tokio::runtime::Runtime;

fn main() -> ExitCode {
    let cli = Cli::parse();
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
        Ok(code) => code,
        Err(error) => {
            eprintln!("ferrmes: {}", with_causes(&error));
            ExitCode::FAILURE
        }
    }
}
