use std::{ffi::OsString, process::ExitCode, sync::LazyLock};

use clap::Args;
use ferrmes_plugins::{Dependencies, Enable, Install, InstallEnd, end_by_interrupt};
use ferrmes_redact::Redactor;

use crate::{
    gateway::{HomeSources, program_folder, start_log},
    logging, with_causes,
};

use super::argparse::{Arguments, Command, Flag, Stop, Takes, unknown};

// Usage and option text from Hermes Agent v1.0.8, MIT: see test-kit/HERMES-LICENSE.
const ROOT: Command = Command {
    name: "ferrmes plugins",
    help: include_str!("plugins/help/plugins.txt"),
    options: &[],
    word: None,
};
const INSTALL: Command = Command {
    name: "ferrmes plugins install",
    help: include_str!("plugins/help/install.txt"),
    options: &[
        Flag::plain("--force").short("-f"),
        Flag::with("--ref", Takes::Text),
        Flag::plain("--allow-removed"),
        Flag::plain("--no-deps"),
        Flag::plain("--yes-deps"),
        Flag::plain("--enable"),
        Flag::plain("--no-enable"),
    ],
    word: Some(("identifier", &[])),
};

#[derive(Debug, Args)]
pub(super) struct Options {
    #[arg(hide = true, allow_hyphen_values = true)]
    words: Vec<OsString>,
}

fn parse(words: Vec<OsString>) -> Result<Arguments, Stop> {
    let at = words
        .iter()
        .position(|word| !word.as_encoded_bytes().starts_with(b"-"))
        .unwrap_or(words.len());
    let mut before = words;
    let mut words = before.split_off(at).into_iter();
    let before = ROOT.parse(before)?.unknown;
    let Some(command) = words.next() else {
        return Err(if before.is_empty() {
            Stop::Mistake("ferrmes needs `plugins install` to install a plugin. Other plugin commands are not available yet.".into())
        } else {
            unknown(&before)
        });
    };
    if command != "install" {
        return Err(Stop::Mistake(format!(
            "ferrmes cannot do `plugins {}` yet. Use `hermes plugins {}`.",
            command.to_string_lossy(),
            command.to_string_lossy()
        )));
    }
    let mut arguments = INSTALL.parse(words)?;
    for pair in [["--enable", "--no-enable"], ["--no-deps", "--yes-deps"]] {
        if let Some((first, next)) = arguments.conflict(pair) {
            return Err(INSTALL.mistake(&format!(
                "argument {next}: not allowed with argument {first}"
            )));
        }
    }
    arguments.unknown.splice(..0, before);
    if arguments.unknown.is_empty() {
        Ok(arguments)
    } else {
        Err(unknown(&arguments.unknown))
    }
}

impl Options {
    pub(super) async fn run(self, home: HomeSources) -> ExitCode {
        let arguments = match parse(self.words) {
            Ok(arguments) => arguments,
            Err(stop) => return stop.end(),
        };
        let folder = match program_folder() {
            Ok(folder) => folder,
            Err(error) => {
                eprintln!("ferrmes: {}", with_causes(&error));
                return ExitCode::FAILURE;
            }
        };
        let home = match home.setup_path().await {
            Ok(home) => home,
            Err(error) => {
                eprintln!("Error: {error}");
                return ExitCode::FAILURE;
            }
        };
        let options = Install {
            source: arguments.word.as_deref().unwrap_or_default().as_ref(),
            force: arguments.has("--force"),
            enable: if arguments.has("--enable") {
                Enable::Yes
            } else if arguments.has("--no-enable") {
                Enable::No
            } else {
                Enable::Ask
            },
            revision: arguments.value("--ref").map(OsString::as_os_str),
            allow_removed: arguments.has("--allow-removed"),
            dependencies: if arguments.has("--no-deps") {
                Dependencies::Skip
            } else if arguments.has("--yes-deps") {
                Dependencies::Prepare
            } else {
                Dependencies::Ask
            },
        };
        let level = start_log(&home).await.level_for_python();
        let write = |line| logging::write_python(&line);
        let ended = options.run(&folder, &home, redact, level, write);
        logging::close();
        let ended = ended.and_then(|end| match end {
            InstallEnd::Code(code) => Ok(ExitCode::from(code)),
            InstallEnd::Interrupted => end_by_interrupt().map(|()| ExitCode::FAILURE),
        });
        ended.unwrap_or_else(|error| {
            eprintln!("ferrmes: {}", redact(&with_causes(&error)));
            ExitCode::FAILURE
        })
    }
}

fn redact(text: &str) -> String {
    static REDACTOR: LazyLock<Redactor> = LazyLock::new(|| Redactor::new(true));
    logging::redact_outgoing(&REDACTOR, text)
}
