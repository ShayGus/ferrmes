//! `hermes doctor`: only the checks of `state.db`. The other checks are not ported.
//!
//! The rules and the texts are those of `hermes_cli/doctor.py`, `hermes_cli/doctor_report.py` and
//! `hermes_cli/doctor_state.py` of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod report;
mod state;

use std::{ffi::OsString, process::ExitCode};

use clap::Args;

use self::report::{Report, Screen};
use super::{
    argparse::{Command, Flag, Stop, Takes, unknown},
    terminal::Terminal,
};
use crate::gateway::{CommandHome, HomeSources};

const COMMAND: Command = Command {
    name: "ferrmes doctor",
    help: include_str!("doctor/help.txt"),
    options: &[
        Flag::plain("--fix"),
        Flag::plain("--live"),
        Flag::with("--ack", Takes::Text),
    ],
    words: &[],
};

#[derive(Debug, Args)]
pub(super) struct Options {
    #[arg(hide = true, allow_hyphen_values = true)]
    words: Vec<OsString>,
}

impl Options {
    pub(super) async fn run(self, home: HomeSources) -> ExitCode {
        let must_fix = match parse(self.words) {
            Ok(must_fix) => must_fix,
            Err(stop) => return stop.end(),
        };
        let home = match CommandHome::open(home).await {
            Ok(home) => home,
            Err(error) => {
                eprintln!("Error: {error}");
                return ExitCode::FAILURE;
            }
        };
        Terminal::run(move |_| {
            let screen = Screen::of_stdout();
            screen.show_title();
            let mut report = Report::default();
            if let Err(error) = state::check(&home, &screen, must_fix, &mut report) {
                eprintln!("Error: {error}");
                return 1;
            }
            screen.show_summary(must_fix, &report);
            u8::from(report.has_issues())
        })
        .await
    }
}

/// Whether to repair what the checks find.
fn parse(words: Vec<OsString>) -> Result<bool, Stop> {
    let arguments = COMMAND.parse(words)?;
    if !arguments.unknown.is_empty() {
        return Err(unknown(&arguments.unknown));
    }
    for option in ["--live", "--ack"] {
        if arguments.has(option) {
            return Err(Stop::Mistake(format!(
                "ferrmes cannot do `doctor {option}` yet. Use `hermes doctor {option}`."
            )));
        }
    }
    Ok(arguments.has("--fix"))
}
