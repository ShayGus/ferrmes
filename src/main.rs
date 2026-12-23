use std::process::ExitCode;

use clap::Parser;
use ferrmes::{Cli, with_causes};

fn main() -> ExitCode {
    let cli = Cli::parse();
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
    let exit_code = runtime.block_on(cli.run()).unwrap_or_else(|error| {
        eprintln!("ferrmes: {}", with_causes(&error));
        ExitCode::FAILURE
    });
    // A disk that hangs in the last write must not hold the end of the program.
    runtime.shutdown_background();
    exit_code
}
