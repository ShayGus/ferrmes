//! `hermes sessions`: the commands that check, repair and shrink `state.db`.
//!
//! The options, the help and the texts are those of `hermes_cli/subcommands/sessions.py` and `hermes_cli/sessions_cmd.py`
//! of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE). The other actions are not ported.

mod journal;
mod markers;
mod optimize;
mod profiles;
mod recover;
mod repair;
mod routing;

use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
    process::ExitCode,
};

use clap::Args;
use ferrmes_storage::{
    Store, StoreError,
    disk_space::{disk_notice, no_space_at},
    says_disk_full,
};

use super::{
    argparse::{Arguments, Command, Flag, Stop, Takes, unknown},
    terminal::Terminal,
};
use crate::gateway::{CommandHome, HomeSources};

const HELP: &str = include_str!("sessions/help/sessions.txt");

macro_rules! command {
    ($name:literal, [$($option:expr),* $(,)?]) => {
        command!($name, None, [$($option),*])
    };
    ($name:literal, $word:expr, [$($option:expr),* $(,)?]) => {
        Command {
            name: concat!("ferrmes sessions ", $name),
            help: include_str!(concat!("sessions/help/", $name, ".txt")),
            options: &[$($option),*],
            word: $word,
        }
    };
}

const REPAIR: Command = command!(
    "repair",
    [Flag::plain("--check-only"), Flag::plain("--no-backup")]
);
const RECOVER: Command = command!(
    "recover",
    [
        Flag::with("--source", Takes::Text).required(),
        Flag::with("--output", Takes::Text),
        Flag::plain("--inspect-only"),
        Flag::with("--work-dir", Takes::Text),
        Flag::with("--chunk-size", Takes::Integer),
        Flag::plain("--allow-partial"),
        Flag::with("--report", Takes::Text),
    ]
);
const REPAIR_PROFILES: Command = command!(
    "repair-profiles",
    [
        Flag::plain("--apply"),
        Flag::plain("--json"),
        Flag::plain("--yes").short("-y"),
        Flag::with("--legacy-main", Takes::OneOf(&["report", "rekey", "move"])),
    ]
);
const REPAIR_ROUTING: Command = command!(
    "repair-routing",
    [
        Flag::plain("--apply"),
        Flag::with("--max-gap-seconds", Takes::Number),
    ]
);
const OPTIMIZE: Command = command!("optimize", [Flag::plain("--force")]);
const OPTIMIZE_STORAGE: Command = command!(
    "optimize-storage",
    [
        Flag::plain("--no-vacuum"),
        Flag::plain("--yes").short("-y"),
        Flag::plain("--force"),
    ]
);
const CLEAN_MARKERS: Command = command!(
    "clean-markers",
    [Flag::plain("--dry-run"), Flag::plain("--no-backup")]
);
const SET_JOURNAL_MODE: Command = command!(
    "set-journal-mode",
    Some(("mode", &["delete", "wal"])),
    [Flag::with("--db", Takes::Text), Flag::plain("--force")]
);
const PORTED: [Command; 8] = [
    REPAIR,
    RECOVER,
    REPAIR_PROFILES,
    REPAIR_ROUTING,
    OPTIMIZE,
    OPTIMIZE_STORAGE,
    CLEAN_MARKERS,
    SET_JOURNAL_MODE,
];

#[derive(Debug, Args)]
pub(super) struct Options {
    #[arg(hide = true, allow_hyphen_values = true)]
    words: Vec<OsString>,
}

/// An action with what the person wrote behind it.
#[derive(Debug, PartialEq)]
struct Action {
    name: &'static str,
    arguments: Arguments,
}

impl Options {
    pub(super) async fn run(self, home: HomeSources) -> ExitCode {
        let action = match parse(self.words) {
            Ok(action) => action,
            Err(stop) => return stop.end(),
        };
        let home = match CommandHome::open(home).await {
            Ok(home) => home,
            Err(error) => {
                eprintln!("Error: {error}");
                return ExitCode::FAILURE;
            }
        };
        Terminal::run(move |terminal| action.run(&home, terminal)).await
    }
}

impl Action {
    fn run(&self, home: &CommandHome, terminal: &Terminal) -> u8 {
        let arguments = &self.arguments;
        match self.name {
            "repair" => repair::run(home, arguments),
            "repair-profiles" => profiles::run(home, arguments, terminal),
            "repair-routing" => routing::run(home, arguments, terminal),
            "clean-markers" => markers::run(home, arguments),
            "recover" => recover::run(home, arguments, terminal),
            "optimize" => optimize::run(home, arguments),
            "optimize-storage" => optimize::run_storage(home, arguments, terminal),
            "set-journal-mode" => journal::run(home, arguments),
            name => {
                eprintln!("{}", refusal_of(name));
                2
            }
        }
    }
}

/// Opens the store for a command that writes to it. While another program uses the file, a command that writes the
/// complete file again does not start, unless the person forces it.
fn with_store(
    home: &CommandHome,
    command: &str,
    is_forced: bool,
    work: impl FnOnce(Store) -> u8,
) -> u8 {
    let store = match Store::open(&home.store_path(), home.options.clone()) {
        Ok(store) => store,
        Err(error) => {
            let error = error.to_string();
            if says_disk_full(&error) || no_space_at(&home.given) {
                let effect = "Your session history cannot be opened until there is room.";
                println!("{}", disk_notice(&home.given, effect, None));
            } else {
                println!(
                    "Could not open your session history database. Run: ferrmes sessions repair to fix it (a backup is \
                     made first)."
                );
            }
            println!("Details: {error}");
            return 1;
        }
    };
    if !is_forced {
        let admin = match home.admin() {
            Ok(admin) => admin,
            Err(error) => return fail(&error),
        };
        if let Some(refusal) = admin.refusal(command, &home.given.join("state.db")) {
            println!("{refusal}");
            return 1;
        }
    }
    work(store)
}

/// The end of a command that the store stopped. Hermes shows a traceback of Python here.
fn fail(error: &StoreError) -> u8 {
    eprintln!("Error: {error}");
    1
}

/// The path as `pathlib` of Python prints it: without `.` and without a second slash.
fn python_path(path: &Path) -> PathBuf {
    let parts = path.components().filter(|part| *part != Component::CurDir);
    let path: PathBuf = parts.collect();
    if path.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        path
    }
}

fn parse(words: Vec<OsString>) -> Result<Action, Stop> {
    let root = Command {
        name: "ferrmes sessions",
        help: HELP,
        options: &[],
        word: None,
    };
    let is_action = |word: &OsString| !word.to_string_lossy().starts_with('-');
    let at = words.iter().position(is_action).unwrap_or(words.len());
    let mut before = words;
    let mut words = before.split_off(at).into_iter();
    let before = root.parse(before)?.unknown;
    let Some(name) = words.next() else {
        return Err(if before.is_empty() {
            refuse("list")
        } else {
            unknown(&before)
        });
    };
    let name = name.to_string_lossy();
    let is_named =
        |command: &&Command| command.name.strip_prefix("ferrmes sessions ") == Some(&name);
    let Some(command) = PORTED.iter().find(is_named) else {
        return Err(if actions().any(|action| action == name) {
            refuse(&name)
        } else {
            Stop::Mistake(format!(
                "ferrmes sessions: '{name}' is not a `ferrmes sessions` command.\nRun `ferrmes sessions --help` to see all \
                 commands."
            ))
        });
    };
    let mut arguments = command.parse(words)?;
    arguments.unknown.splice(..0, before);
    if !arguments.unknown.is_empty() {
        return Err(unknown(&arguments.unknown));
    }
    Ok(Action {
        name: command.name.trim_start_matches("ferrmes sessions "),
        arguments,
    })
}

/// The names of all actions of Hermes, as its usage has them.
fn actions() -> impl Iterator<Item = &'static str> {
    let names = HELP
        .split_once('{')
        .and_then(|(_, rest)| rest.split_once('}'));
    names.map_or("", |(names, _)| names).split(',')
}

fn refuse(action: &str) -> Stop {
    Stop::Mistake(refusal_of(action))
}

fn refusal_of(action: &str) -> String {
    format!("ferrmes cannot do `sessions {action}` yet. Use `hermes sessions {action}`.")
}
