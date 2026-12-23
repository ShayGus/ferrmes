//! Which commands work in a chat on this computer. A command in the list of all commands is not automatically allowed.

use super::super::{
    quoting,
    step::{Explain, Step, wrong},
};
use crate::gateway::python::{strip, words};

/// They only read. Each one was tried with a chat on this computer.
const READS: [&str; 15] = [
    "help",
    "status",
    "context",
    "version",
    "whoami",
    "usage",
    "insights",
    "profile",
    "diff",
    "memory",
    "kanban",
    "billing",
    "suggestions",
    "bundles",
    "skills",
];
/// They change something with the same work as in a chat app.
const CONTROLS: [&str; 10] = [
    "title",
    "goal",
    "loop",
    "review",
    "refine",
    "debug",
    "curator",
    "login",
    "autoprune",
    "pause",
];
/// They only make a message for the agent, and the client sends it.
const PROMPTS: [&str; 5] = ["plan", "learn", "init", "moa", "blueprint"];
const SETTINGS: [&str; 9] = [
    "reasoning",
    "voice",
    "approvals",
    "footer",
    "busy",
    "verbose",
    "yolo",
    "fast",
    "personality",
];
const APPROVALS: [&str; 2] = ["approve", "deny"];
/// The gateway writes the same text as the terminal did.
const REPORTS: [&str; 2] = ["toolsets", "platforms"];
/// The commands of the timed jobs. Only the gateway that runs the jobs may change them.
const OF_OWNER: &str = "cron";
/// They start an agent for their own text. So only they take files.
const WITH_FILES: [&str; 2] = ["review", "refine"];
/// The commands about the changes of the memory and of the skills that wait for a yes.
const REVIEWS: [&str; 7] = [
    "approve", "apply", "reject", "deny", "drop", "approval", "mode",
];
const BOARD_READS: [&str; 15] = [
    "",
    "help",
    "--help",
    "-h",
    "?",
    "list",
    "ls",
    "show",
    "stats",
    "assignees",
    "context",
    "runs",
    "log",
    "diagnostics",
    "diag",
];

/// What a command does in a chat on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Read,
    Control,
    Refused,
}

impl Verdict {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Control => "control",
            Self::Refused => "refused",
        }
    }
}

pub(super) fn is_prompt(name: &str) -> bool {
    PROMPTS.contains(&name)
}

pub(super) fn is_approval(name: &str) -> bool {
    APPROVALS.contains(&name)
}

pub(super) fn is_report(name: &str) -> bool {
    REPORTS.contains(&name)
}

pub(super) fn is_of_owner(name: &str) -> bool {
    name == OF_OWNER
}

pub(super) fn takes_files(name: &str) -> bool {
    WITH_FILES.contains(&name)
}

/// Whether the command changes the goal or the loop of the chat. All clients show them.
pub(super) fn is_automation(name: &str) -> bool {
    ["goal", "loop"].contains(&name)
}

fn split(arg: &str) -> Step<Vec<String>> {
    quoting::split(arg).map_err(|problem| wrong("arg").explain(problem.to_string()))
}

/// The first word, also when a later one has an open quotation mark.
pub(super) fn first_word(arg: &str) -> String {
    words(arg).next().unwrap_or_default().to_lowercase()
}

/// The verb of `/kanban`, without the name of the board.
fn board_verb(arg: &str) -> Step<String> {
    let mut tokens = split(arg)?.into_iter();
    while let Some(token) = tokens.next() {
        if token == "--board" {
            tokens.next();
        } else if !token.starts_with("--board=") {
            return Ok(token.to_lowercase());
        }
    }
    Ok(String::new())
}

/// Whether `/cron` only shows the jobs.
fn is_job_read(arg: &str) -> Step<bool> {
    let tokens = split(arg)?;
    let Some((verb, flags)) = tokens.split_first() else {
        return Ok(true);
    };
    let is_all = |flag: &String| flag == "--all" || flag == "-a";
    Ok(verb.to_lowercase() == "list" && flags.iter().all(is_all))
}

/// `name` is the full name of a command.
pub(super) fn verdict(name: &str, arg: &str) -> Step<Verdict> {
    let word = first_word(arg);
    let has_no_arg = words(arg).next().is_none();
    let is_refused = match name {
        // The sound of a chat on this computer plays only in its client.
        "voice" => strip(arg).to_lowercase() == "tts",
        "platforms" => ["pause", "resume"].contains(&word.as_str()),
        _ => false,
    };
    if is_refused {
        return Ok(Verdict::Refused);
    }
    if is_of_owner(name) {
        return Ok(if is_job_read(arg)? {
            Verdict::Read
        } else {
            Verdict::Control
        });
    }
    let is_control = match name {
        "model" => word == "--runtime",
        "skills" | "memory" => REVIEWS.contains(&word.as_str()),
        _ => {
            CONTROLS.contains(&name)
                || is_prompt(name)
                || SETTINGS.contains(&name)
                || is_approval(name)
        }
    };
    if is_control {
        return Ok(Verdict::Control);
    }
    let is_read = match name {
        "skills" => ["", "pending", "diff"].contains(&word.as_str()),
        "memory" => ["", "pending"].contains(&word.as_str()),
        "usage" | "suggestions" => has_no_arg,
        "kanban" => BOARD_READS.contains(&board_verb(arg)?.as_str()),
        _ => is_report(name) || READS.contains(&name),
    };
    Ok(if is_read {
        Verdict::Read
    } else {
        Verdict::Refused
    })
}

/// What the person can use in place of a command that works only on the computer of the client.
pub(super) fn hint(name: &str, arg: &str, is_only_for_apps: bool) -> Option<String> {
    let hint = |name: &str| {
        Some(match name {
            "backup export" => "Run `hermes profile export [name] -o <file>` in a terminal.",
            "backup import" => {
                "Run `hermes profile import <archive> [--name <name>]` in a terminal."
            }
            "backup snapshot" => {
                "Run `hermes backup --quick` in a terminal (restore: `hermes --cli`, then /backup snapshot restore)."
            }
            "backup" => {
                "Run `hermes backup --quick` or `hermes profile export|import` in a terminal."
            }
            "platforms pause" => {
                "Send `/platforms pause <name>` from a messaging chat: it acts on the running gateway."
            }
            "platforms resume" => {
                "Send `/platforms resume <name>` from a messaging chat: it acts on the running gateway."
            }
            "handoff" => {
                "Hand off from the classic CLI: `hermes --cli --resume <session>`, then /handoff <platform>."
            }
            "pet hatch" => {
                "Generate a pet from the classic CLI (`hermes --cli`, then /pet hatch), or use /pet to pick one."
            }
            "worktree" => {
                "Start in a fresh worktree with `hermes -w`, or use the classic CLI (`hermes --cli`)."
            }
            "palette" => "Type / to search commands (the composer completes and filters them).",
            _ => return None,
        })
    };
    if let Some(hint) = hint(&format!("{name} {}", first_word(arg))).or_else(|| hint(name)) {
        return Some(hint.to_owned());
    }
    is_only_for_apps
        .then(|| format!("/{name} only runs in a messaging chat (Telegram, Discord, Slack, ...)."))
}
