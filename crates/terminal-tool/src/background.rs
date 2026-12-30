//! The answer for a program that goes on in the background.
//!
//! The texts are copied from `tools/terminal_tool_background.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use serde_json::{Value, json};

use crate::answer::{Fields, fallback_note};
use crate::loggers;
use crate::programs::Program;
use crate::request::{Background, Notice};
use crate::shell::Fallback;

const SILENT_HINT: &str = "background=true without notify_on_complete=true means this process runs SILENTLY — you will \
    not be told when it exits. If this is a bounded task (test suite, build, CI poller, deploy, anything with a defined \
    end), you almost certainly wanted notify_on_complete=true so the system pings you on exit. Re-launch with \
    notify_on_complete=true, or block on it with process_manage(action='wait', session_id=..., timeout=...) to learn \
    the outcome. Only ignore this hint for genuine long-lived processes that never exit (servers, watchers, daemons).";
const POLLER_HINT: &str = "This looks like a homebrewed CI poller built from `gh pr view --json statusCheckRollup` \
    and/or `gh pr checks | jq`. That shape has burned us repeatedly in hermes-agent dev work (PRs #31329, #31448, \
    #31695, #31709, #31745, #32264, #33131) — stdout buffering kills output capture, jq null-key edge cases silently \
    exit the loop, conclusion-vs-status field confusion exits early with bogus all-green verdicts, TTY-only summary \
    banners never appear when piped. Use the canonical snippets in the green-ci-policy skill instead: the \
    exit-code-driven `gh pr checks $PR >/dev/null` (rc 0 = green, 8 = pending, else fail) for exit-on-first-fail \
    behavior, or the column-2 awk-on-tabs poller (`awk -F\"\\t\" \"$2==\\\"pending\\\"\"`) for sharded matrices. Load \
    skill_view(name='github/hermes-agent-dev', file_path='references/green-ci-policy.md') for the verbatim snippets. \
    If you must roll a custom loop with rich structured output, write each tick to a known file (`tee -a \
    $TMPDIR/ci.log`) and rely on `process_manage(action='log')` to read THAT file — do not rely on background-process \
    stdout capture for line-buffered shell loops.";
const CONVERTED_NOTE: &str = "Ran in the background (the trailing & was converted to background=true; ferrmes tracks the \
    process). Do NOT re-run it. Use process_manage (poll/log/wait/kill, session_id above) to check it.";
const NO_NOTICES_NOTE: &str = "notify_on_complete / watch_patterns are not available in this session — it cannot receive \
    an async completion after the turn ends (a one-shot runner such as `hermes -z`, a /bg background task, a cron job, \
    a Kanban worker, a hosted agent, or a stateless HTTP endpoint). The process is running in the background; block on \
    its result with process_manage(action='wait', session_id=..., timeout=120), repeating the wait while it runs, \
    instead of polling.";
const NO_TERMINAL_NOTE: &str = "PTY disabled for this command because it expects piped stdin/EOF (for example gh auth \
    login --with-token). For local background processes, call process_manage(action='close') after writing so it \
    receives EOF.";

/// Why the program is in the background.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cause {
    Asked,
    /// The command ended with `&`.
    Converted,
    /// The model wanted to wait longer than a call can. The text is the time in its words.
    TooLong {
        requested: String,
        most: i64,
    },
}

/// A program that started, and how.
#[derive(Debug)]
pub(crate) struct Started<'a> {
    pub(crate) command: &'a str,
    /// The folder where it had to start.
    pub(crate) cwd: &'a str,
    pub(crate) wishes: &'a Background,
    pub(crate) cause: &'a Cause,
    pub(crate) lost_terminal: bool,
    pub(crate) approval: Option<String>,
}

impl Started<'_> {
    pub(crate) fn answer(self, program: &Program) -> Fields {
        let mut fields = Fields::new();
        let mut add = |name: &str, value: Value| {
            fields.insert(name.to_owned(), value);
        };
        add("output", "Background process started".into());
        add("session_id", program.id().into());
        add("pid", program.pid().into());
        add("exit_code", 0.into());
        add("error", Value::Null);
        if self.wishes.persists {
            add("persist_on_release", true.into());
        }
        if program.cwd() != self.cwd {
            let fallback = Fallback {
                requested: self.cwd.to_owned(),
                used: program.cwd().to_owned(),
            };
            add("cwd_fallback", fallback_note(&fallback).into());
        }
        if let Some(approval) = self.approval {
            add("approval", approval.into());
        }
        if self.lost_terminal {
            add("pty_note", NO_TERMINAL_NOTE.into());
        }
        let wants_notice = self.wishes.wants_notice != Notice::Never;
        let silent = if *self.cause == Cause::Converted {
            add("auto_backgrounded", CONVERTED_NOTE.into());
            None
        } else {
            (!wants_notice).then_some(SILENT_HINT)
        };
        let poller = is_poller(self.command).then_some(POLLER_HINT);
        let hints: Vec<&str> = silent.into_iter().chain(poller).collect();
        if !hints.is_empty() {
            add("hint", hints.join("\n\n").into());
        }
        // No part of ferrmes brings a notice to a chat yet. The model gets the answer of a chat that cannot receive one,
        // so it waits for the program instead of for a notice that never comes.
        if wants_notice {
            tracing::info!(
                target: loggers::TOOL,
                "background proc {}: async delivery unsupported on this session; notify_on_complete/watch_patterns \
                 disabled",
                program.id()
            );
            add("notify_on_complete", json!(false));
            add("notify_unsupported", NO_NOTICES_NOTE.into());
        }
        if self.wishes.has_heartbeat {
            add(
                "heartbeat_ignored",
                "heartbeat needs notify=true delivery, which this session cannot receive".into(),
            );
        }
        if let Cause::TooLong { requested, most } = self.cause {
            let note = format!(
                "Requested foreground timeout {requested}s exceeds the {most}s cap, so this command was started as a \
                 tracked background process instead of being refused. Do NOT re-run it. This session cannot receive \
                 completion notifications: block on it with process_manage(action=\"wait\", session_id=..., \
                 timeout=120), repeating the wait while it runs, and never spin on action=\"poll\"."
            );
            add("promoted_from_foreground", note.into());
        }
        fields
    }
}

/// Whether the command is a loop that waits for the checks of a pull request in a way that often fails.
fn is_poller(command: &str) -> bool {
    let has = |words: &[&str]| words.iter().any(|word| command.contains(word));
    command.contains("statusCheckRollup")
        || (has(&["gh pr view", "gh pr checks"]) && has(&[" jq ", "| jq", "$(jq"]))
}
