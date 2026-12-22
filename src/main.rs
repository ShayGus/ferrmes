use std::process::ExitCode;

use clap::Parser;
use ferrmes::{Cli, with_causes};

#[tokio::main]
async fn main() -> ExitCode {
    match Cli::parse().run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferrmes: {}", with_causes(&error));
            ExitCode::FAILURE
        }
    }
}
