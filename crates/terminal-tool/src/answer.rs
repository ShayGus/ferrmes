//! The answers of the tool to the model.
//!
//! The texts and the order of the fields are the ones of `tools/terminal_tool.py` and `tools/terminal_tool_result.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ferrmes_tools::ToolContext;
use ferrmes_tools::json_fmt::format_with_commas;
use ferrmes_tools::results::truncate_head_tail;
use ferrmes_tools::spill_safety::write_text_exclusive;
use serde_json::{Map, Value, json};

use crate::evidence::{self, Run};
use crate::hints::{hidden_failure, meaning_of_exit, next_step, strip_ansi};
use crate::host::Host;
use crate::loggers;
use crate::paths::real;
use crate::shell::{Fallback, Outcome};
use crate::sudo;
use crate::text::python_strip;

pub(crate) type Fields = Map<String, Value>;

/// The code of a command that did not run.
pub(crate) const NOT_RUN: i32 = -1;

/// The answer for a command that did not run or that broke.
pub(crate) fn failure(error: impl Into<String>, code: i32, status: Option<&str>) -> Fields {
    let mut fields = Fields::new();
    fields.insert("output".to_owned(), "".into());
    fields.insert("exit_code".to_owned(), code.into());
    fields.insert("error".to_owned(), error.into().into());
    if let Some(status) = status {
        fields.insert("status".to_owned(), status.into());
    }
    fields
}

/// Tells the model that its command ran in another folder.
pub(crate) fn fallback_note(fallback: &Fallback) -> String {
    let Fallback { requested, used } = fallback;
    format!(
        "Working directory {requested} no longer exists or is not accessible; this command ran in {used} instead, \
         so relative paths resolved there. Check where you are before anything destructive and `cd` to the intended \
         directory explicitly."
    )
}

/// Hides the keys in the output of a command.
fn redact(ctx: &ToolContext, host: &Host, command: &str, output: &str) -> String {
    let is_in_home = |path: &str| {
        let path = real(&host.expand_user(path));
        // The folder of a profile is `profiles/<name>` in the one of all profiles.
        let profiles = host.hermes_home.parent();
        let root = profiles
            .filter(|folder| folder.ends_with("profiles"))
            .and_then(Path::parent);
        [Some(host.hermes_home.as_path()), root]
            .into_iter()
            .flatten()
            .any(|home| path.starts_with(real(home)))
    };
    ctx.redactor.redact_terminal(
        &ctx.secrets.redact(output),
        Some(command),
        is_in_home,
        false,
    )
}

/// A command that came to its end, or that was stopped.
pub(crate) struct Finished<'a> {
    pub(crate) command: &'a str,
    /// The folder where it had to start.
    pub(crate) cwd: &'a str,
    pub(crate) outcome: Outcome,
    pub(crate) sudo: &'a sudo::Access,
    /// How the command got its permission.
    pub(crate) approval: Option<String>,
}

impl Finished<'_> {
    pub(crate) fn answer(self, ctx: &ToolContext, host: &Host) -> Fields {
        let Outcome {
            output,
            code,
            sudo_messages,
            cwd,
            fallback,
            file,
            pipe_status,
            ..
        } = self.outcome;
        let messages: Vec<&str> = sudo_messages.iter().map(String::as_str).collect();
        let explained = self.sudo.explain(self.command, output, &messages);
        let output = truncate_head_tail(
            &explained.output,
            ctx.output_limits.max_bytes,
            "OUTPUT",
            &ctx.secrets,
        );
        // Without the control codes the model cannot copy them into a file.
        let output = strip_ansi(&output);
        let output = redact(ctx, host, self.command, python_strip(&output));

        let meaning = meaning_of_exit(self.command, code);
        let hint = if code == 0 {
            hidden_failure(self.command, &output).map(Into::into)
        } else if meaning.is_none() {
            next_step(code, &output)
        } else {
            None
        };
        let moved = cwd.filter(|cwd| real(Path::new(cwd)) != real(Path::new(self.cwd)));
        let approval = self.approval.map(|note| {
            // A command can end with 130 by itself. Only the line of the shell tells about a stop.
            if code == 130 && output.contains("[Command interrupted]") {
                format!("{}, then interrupted.", note.trim_end_matches('.'))
            } else {
                note
            }
        });

        let mut fields = Fields::new();
        fields.insert("output".to_owned(), output.as_str().into());
        fields.insert("exit_code".to_owned(), code.into());
        fields.insert("error".to_owned(), Value::Null);
        let mut add = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value);
            }
        };
        add("cwd", moved.map(Into::into));
        add(
            "cwd_fallback",
            fallback.map(|fallback| fallback_note(&fallback).into()),
        );
        if let Some((path, total)) = file.and_then(|file| clean_file(ctx, host, self.command, file))
        {
            let shown = path.display();
            let note = format!(
                "Output exceeded the capture window (head+tail shown). Full output ({} chars) saved to {shown} — \
                 search it with search_files or page it with read_file instead of re-running the command.",
                format_with_commas(total)
            );
            add("output_total_chars", Some(total.into()));
            add("full_output_path", Some(shown.to_string().into()));
            add("truncation_note", Some(note.into()));
        }
        let run = Run {
            command: self.command,
            cwd: self.cwd,
            code,
            pipeline: pipe_status.as_deref(),
        };
        add(
            "verification_evidence",
            evidence_of(ctx, host, &run, &output),
        );
        add("approval", approval.map(Into::into));
        add("exit_code_meaning", meaning.map(Into::into));
        add("hint", hint.map(Into::into));
        add(
            "sudo_auth_failed",
            explained.is_refused.then(|| json!(true)),
        );
        add(
            "sudo_cache_cleared",
            explained.is_forgotten.then(|| json!(true)),
        );
        fields
    }
}

/// What the command proves about the project, for a chat with that question. An error must not take the answer away.
fn evidence_of(ctx: &ToolContext, host: &Host, run: &Run<'_>, output: &str) -> Option<Value> {
    let ids = &ctx.call_ids;
    let session = [&ids.session_id, &ids.task_id];
    let session = session.into_iter().flatten().find(|id| !id.is_empty());
    let session = session.map_or("default", String::as_str);
    evidence::record(host, session, run, output).unwrap_or_else(|error| {
        tracing::debug!(target: loggers::RESULT, "verification evidence recording failed: {error}");
        None
    })
}

/// Hides the keys in the file with the whole output. A file that keeps them must not stay.
fn clean_file(
    ctx: &ToolContext,
    host: &Host,
    command: &str,
    (path, total): (PathBuf, usize),
) -> Option<(PathBuf, usize)> {
    let clean = || -> io::Result<()> {
        let raw = fs::read(&path)?;
        let raw = String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw));
        // Python reads each end of a line as `\n`.
        let text = strip_ansi(&raw.replace("\r\n", "\n").replace('\r', "\n"));
        write_text_exclusive(&path, &redact(ctx, host, command, &text), true, true)
    };
    match clean() {
        Ok(()) => Some((path, total)),
        Err(error) => {
            tracing::debug!("spill redaction failed; dropping spill handle: {error}");
            fs::remove_file(&path).ok();
            None
        }
    }
}
