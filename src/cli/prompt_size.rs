//! `hermes prompt-size`: how large the start of a new chat is.
//!
//! The rules and the texts are those of `hermes_cli/prompt_size.py` of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::Args;
use ferrmes_prompt::render_breakdown;

use super::{
    argparse::{Command, Flag, Stop, Takes, unknown},
    terminal::Terminal,
};
use crate::gateway;

const COMMAND: Command = Command {
    name: "ferrmes prompt-size",
    help: include_str!("prompt_size/help.txt"),
    options: &[Flag::with("--platform", Takes::Text), Flag::plain("--json")],
    words: &[],
};

#[derive(Debug, Args)]
pub(super) struct Options {
    #[arg(hide = true, allow_hyphen_values = true)]
    words: Vec<OsString>,
}

struct Wanted {
    platform: String,
    is_json: bool,
}

impl Options {
    pub(super) async fn run(self, home: PathBuf) -> ExitCode {
        let wanted = match parse(self.words) {
            Ok(wanted) => wanted,
            Err(stop) => return stop.end(),
        };
        gateway::start_log(&home).await;
        Terminal::run(move |_| {
            println!("{}", wanted.answer(&home));
            0
        })
        .await
    }
}

impl Wanted {
    fn answer(&self, home: &Path) -> String {
        let size = gateway::prompt_size(home, &self.platform);
        let answer = size.and_then(|size| {
            let text = if self.is_json {
                serde_json::to_string_pretty(&size).map_err(|error| error.to_string())?
            } else {
                render_breakdown(&size)
            };
            // Hermes makes the system text two times, and each time it says what did not fit.
            let warnings = size.warnings.iter().chain(&size.warnings);
            let lines: Vec<_> = warnings
                .map(String::as_str)
                .chain([text.as_str()])
                .collect();
            Ok(lines.join("\n"))
        });
        answer.unwrap_or_else(|error| format!("Could not compute prompt-size breakdown: {error}"))
    }
}

fn parse(words: Vec<OsString>) -> Result<Wanted, Stop> {
    let arguments = COMMAND.parse(words)?;
    if !arguments.unknown.is_empty() {
        return Err(unknown(&arguments.unknown));
    }
    let platform = arguments.value("--platform");
    let platform = platform.map(|name| name.to_string_lossy().into_owned());
    Ok(Wanted {
        platform: platform
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "cli".to_owned()),
        is_json: arguments.has("--json"),
    })
}
