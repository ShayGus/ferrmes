use std::{env, process::ExitCode};

use ferrmes::{Command, UnknownCommand};

fn main() -> ExitCode {
    match Command::parse(env::args_os().skip(1)) {
        Ok(Command::Version) => {
            println!("ferrmes {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Err(UnknownCommand) => {
            eprintln!("ferrmes is not ready: only --version works");
            ExitCode::from(2)
        }
    }
}
